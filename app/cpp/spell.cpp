#include <fcq/qapp.h>
#include <fcq/spell.h>

#include <QtCore/QDir>
#include <QtCore/QFile>
#include <QtCore/QHash>
#include <QtCore/QLocale>
#include <QtCore/QMap>
#include <QtCore/QSet>
#include <QtCore/QStandardPaths>
#include <QtCore/QStringConverter>
#include <QtQml/QQmlEngine>

#include <algorithm>
#include <memory>
#include <optional>

#ifdef Q_OS_WIN
#include <spellcheck.h>
#include <wrl/client.h>
#pragma comment(lib, "ole32.lib")
#elif defined(Q_OS_LINUX)
#include <hunspell/hunspell.hxx>
#endif

using namespace Qt::StringLiterals;

namespace {

#ifdef Q_OS_WIN
using Microsoft::WRL::ComPtr;

// Never released, COM is shut down before static destructors would run.
ISpellChecker* s_checker = nullptr;

ISpellCheckerFactory* factory()
{
    static ISpellCheckerFactory* const f = [] {
        ISpellCheckerFactory* f = nullptr;
        CoCreateInstance(__uuidof(SpellCheckerFactory), nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&f));
        return f;
    }();
    return f;
}

LPCWSTR wide(const QString& s) { return reinterpret_cast<LPCWSTR>(s.utf16()); }

QStringList strings(IEnumString* e)
{
    QStringList out;
    LPOLESTR s = nullptr;
    while (e && e->Next(1, &s, nullptr) == S_OK) {
        out.append(QString::fromWCharArray(s));
        CoTaskMemFree(s);
    }
    return out;
}

QStringList codes()
{
    ComPtr<IEnumString> e;
    if (factory())
        factory()->get_SupportedLanguages(&e);
    return strings(e.Get());
}

bool open(const QString& code)
{
    if (s_checker)
        s_checker->Release();
    s_checker = nullptr;
    return factory() && SUCCEEDED(factory()->CreateSpellChecker(wide(code), &s_checker));
}

bool correct(const QString& word)
{
    ComPtr<IEnumSpellingError> errors;
    ComPtr<ISpellingError> error;
    return FAILED(s_checker->Check(wide(word), &errors)) || errors->Next(&error) != S_OK;
}

QStringList suggest(const QString& word)
{
    ComPtr<IEnumString> e;
    s_checker->Suggest(wide(word), &e);
    return strings(e.Get());
}

void learn(const QString& word) { s_checker->Add(wide(word)); }

#elif defined(Q_OS_LINUX)
std::unique_ptr<Hunspell> s_dict;
QStringEncoder s_encode;
QStringDecoder s_decode;
QString s_personal;

QMap<QString, QString> dictionaries()
{
    QStringList dirs = QStandardPaths::locateAll(QStandardPaths::GenericDataLocation, u"hunspell"_s, QStandardPaths::LocateDirectory);
    dirs << u"/usr/share/hunspell"_s << u"/usr/share/myspell"_s << u"/usr/share/myspell/dicts"_s;
    QMap<QString, QString> found;
    for (const QString& dir : dirs)
        for (const QFileInfo& aff : QDir(dir).entryInfoList({ u"*.aff"_s }, QDir::Files)) {
            const QString base = aff.absolutePath() + u'/' + aff.completeBaseName();
            if (!found.contains(aff.completeBaseName()) && QFileInfo::exists(base + u".dic"))
                found.insert(aff.completeBaseName(), base);
        }
    return found;
}

QStringList codes() { return dictionaries().keys(); }

// Not every dictionary converts a typographic apostrophe itself.
std::string encoded(const QString& s) { return QByteArray(s_encode.encode(QString(s).replace(u'’', u'\''))).toStdString(); }

bool open(const QString& code)
{
    const QString base = dictionaries().value(code);
    s_dict.reset(base.isEmpty() ? nullptr : new Hunspell(QFile::encodeName(base + u".aff").constData(), QFile::encodeName(base + u".dic").constData()));
    if (!s_dict)
        return false;
    const char* encoding = s_dict->get_dict_encoding().c_str();
    s_encode = QStringEncoder(encoding, QStringConverter::Flag::Stateless);
    s_decode = QStringDecoder(encoding, QStringConverter::Flag::Stateless);
    if (!s_encode.isValid() || !s_decode.isValid())
        return false;
    // Hunspell's own personal word list, which KDE's Sonnet uses too.
    s_personal = QDir::home().filePath(u".hunspell_"_s + code);
    QFile words(s_personal);
    if (words.open(QIODevice::ReadOnly | QIODevice::Text))
        while (!words.atEnd())
            if (const QString w = QString::fromUtf8(words.readLine()).trimmed(); !w.isEmpty())
                s_dict->add(encoded(w));
    return true;
}

bool correct(const QString& word) { return s_dict->spell(encoded(word)); }

QStringList suggest(const QString& word)
{
    QStringList out;
    for (const std::string& s : s_dict->suggest(encoded(word)))
        out.append(s_decode.decode(QByteArrayView(s.data(), qsizetype(s.size()))));
    return out;
}

void learn(const QString& word)
{
    s_dict->add(encoded(word));
    QFile words(s_personal);
    if (words.open(QIODevice::Append | QIODevice::Text))
        words.write(word.toUtf8() + '\n');
}

#else
QStringList codes() { return {}; }
bool open(const QString&) { return false; }
bool correct(const QString&) { return true; }
QStringList suggest(const QString&) { return {}; }
void learn(const QString&) { }
#endif

struct {
    std::optional<QString> wanted;
    bool ready = false;
    QHash<QString, bool> known;
    QSet<QString> ignored;
} s;

QString normal(QString code) { return code.replace(u'-', u'_'); }

QString name(const QString& code)
{
    const QLocale l(code);
    if (l.language() == QLocale::C)
        return code;
    const QString c = normal(code);
    QString n = QLocale::languageToString(l.language());
    if (c.startsWith(l.name()))
        n += u" ("_s + QLocale::territoryToString(l.territory()) + u')';
    if (c != l.name() && c != l.name().section(u'_', 0, 0))
        n += u" ["_s + code + u']';
    return n;
}

QString defaultCode(const QStringList& all)
{
    const QStringList wanted = QLocale::system().uiLanguages(QLocale::TagSeparator::Underscore);
    for (const QString& ui : wanted)
        for (const QString& c : all)
            if (normal(c) == ui)
                return c;
    for (const QString& ui : wanted)
        for (const QString& c : all)
            if (QLocale(c).language() == QLocale(ui).language())
                return c;
    return all.value(0);
}

bool use(const QString& language)
{
    if (s.wanted != language) {
        s.wanted = language;
        s.known.clear();
        const QStringList all = codes();
        s.ready = open(all.contains(language) ? language : defaultCode(all));
    }
    return s.ready;
}

} // namespace

QVariantList Spell::languages() const
{
    QList<std::pair<QString, QString>> named;
    for (const QString& code : codes())
        named.append({ name(code), code });
    std::sort(named.begin(), named.end());
    QVariantList out;
    for (const auto& [n, code] : named)
        out.append(QVariantMap { { u"name"_s, n }, { u"code"_s, code } });
    return out;
}

QString Spell::defaultLanguage() const { return defaultCode(codes()); }

QStringList Spell::suggestions(const QString& word) const { return s.ready ? suggest(word).mid(0, 5) : QStringList(); }

void Spell::add(const QString& word)
{
    if (!s.ready)
        return;
    learn(word);
    s.known.clear();
}

void Spell::ignore(const QString& word) { s.ignored.insert(word); }

bool Spell::misspelled(const QString& language, const QString& word)
{
    if (!use(language) || s.ignored.contains(word))
        return false;
    if (word.size() > 64)
        return !correct(word);
    auto it = s.known.constFind(word);
    if (it == s.known.cend()) {
        if (s.known.size() >= 10000)
            s.known.clear();
        it = s.known.insert(word, !correct(word));
    }
    return *it;
}

bool fcq_spell_supported()
{
    static const bool supported = !codes().isEmpty();
    return supported;
}

void fcq_register_spell()
{
    qmlRegisterType<Spell>("fcq.native", 1, 0, "Spell");
}
