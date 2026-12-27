#include <fcq/inputformat.h>
#include <fcq/spell.h>

#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QJsonObject>
#include <QtCore/QRegularExpression>
#include <QtCore/QTimer>
#include <QtGui/QAbstractTextDocumentLayout>
#include <QtGui/QFontDatabase>
#include <QtGui/QFontInfo>
#include <QtGui/QFontMetricsF>
#include <QtGui/QGuiApplication>
#include <QtGui/QPalette>
#include <QtGui/QTextBlock>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtGui/QTextLayout>
#include <QtQml/QQmlEngine>

#include <algorithm>
#include <utility>

using namespace Qt::StringLiterals;

namespace {

constexpr int kHidden = -1;
constexpr int kPlaceholder = -2;
constexpr int kRoom = -3;
constexpr int kDim = -4;

QString helperFont(const char* file)
{
    static QHash<QString, QString> families;
    const QString name = QString::fromLatin1(file);
    if (!families.contains(name)) {
        const QStringList f = QFontDatabase::applicationFontFamilies(QFontDatabase::addApplicationFont(u":/qt/qml/fcq/fonts/" + name));
        families.insert(name, f.value(0));
    }
    return families.value(name);
}

// Tags out of the way: zero width in FCQ Blank (one empty glyph for all of Unicode); the cursor
// still steps through. No fallback font: Qt would draw emoji in the colour emoji font.
QTextCharFormat hiddenFormat()
{
    QTextCharFormat f;
    f.setFontFamilies(QStringList { helperFont("fcq-blank.ttf") });
    f.setFontStyleStrategy(QFont::NoFontMerging);
    f.setForeground(Qt::transparent);
    return f;
}

} // namespace

InputFormat::InputFormat(QObject* parent)
    : QObject(parent)
{
}

InputFormat::~InputFormat()
{
    if (m_doc)
        disconnect(m_doc, nullptr, this, nullptr);
}

QTextDocument* InputFormat::textDocument() const { return m_quickDoc ? m_quickDoc->textDocument() : nullptr; }

void InputFormat::setDocument(QQuickTextDocument* document)
{
    if (document == m_quickDoc)
        return;
    detach();
    m_quickDoc = document;
    attach();
    emit documentChanged();
}

void InputFormat::setPreview(bool on)
{
    if (on == m_preview)
        return;
    detach();
    m_preview = on;
    attach();
    emit previewChanged();
}

void InputFormat::setFixes(bool on)
{
    if (on == m_fixes)
        return;
    detach();
    m_fixes = on;
    attach();
    emit fixesChanged();
}

void InputFormat::setSpellcheck(bool on)
{
    if (on == m_spellcheck)
        return;
    detach();
    m_spellcheck = on;
    attach();
    emit spellcheckChanged();
}

void InputFormat::setSpellLanguage(const QString& language)
{
    if (language == m_language)
        return;
    m_language = language;
    if (m_spellcheck)
        refresh();
}

void InputFormat::attach()
{
    QTextDocument* doc = textDocument();
    if (!(m_preview || m_fixes || m_spellcheck) || !doc)
        return;
    m_doc = doc;
    // Positions are stale until parsed (cursor moves come in between).
    connect(doc, &QTextDocument::contentsChange, this, [this](int at, int, int added) {
        m_stale = true;
        m_typed = { at, at + added };
    });
    connect(doc, &QTextDocument::contentsChanged, this, &InputFormat::contentsChanged);
    m_text.clear();
    contentsChanged();
}

void InputFormat::detach()
{
    if (!m_doc)
        return;
    disconnect(m_doc, nullptr, this, nullptr);
    m_runs.clear();
    m_elements.clear();
    m_wrong.clear();
    m_text.clear();
    apply(true);
    m_doc = nullptr;
}

void InputFormat::setCursorPosition(int position)
{
    if (position == m_cursor)
        return;
    m_cursor = position;
    emit cursorChanged();
    if (!m_stale) {
        apply(false);
    }
}

void InputFormat::setSelectionStart(int position)
{
    if (position == m_selStart)
        return;
    m_selStart = position;
    emit cursorChanged();
    if (!m_stale) {
        apply(false);
    }
}

void InputFormat::setSelectionEnd(int position)
{
    if (position == m_selEnd)
        return;
    m_selEnd = position;
    emit cursorChanged();
    if (!m_stale) {
        apply(false);
    }
}

void InputFormat::setAnalysis(const QJSValue& f)
{
    m_analysisFn = f;
    refresh();
}

void InputFormat::refresh()
{
    m_text.clear();
    contentsChanged();
}

void InputFormat::contentsChanged()
{
    if (!m_doc)
        return;
    const QString text = m_doc->toPlainText();
    const auto [from, to] = std::exchange(m_typed, { -1, -1 });
    if (text != m_text) {
        m_text = text;
        parse(m_fixes ? from : -1, to);
        checkSpelling();
        m_stale = false;
        if (m_fixes && to > from)
            QTimer::singleShot(0, this, [this, text, found = m_fix, to] { fix(text, found, to); });
    } else if (QObject* edit = m_quickDoc ? m_quickDoc->parent() : nullptr) {
        // A step that changed no text (only sup/sub, or a cursor move typing's undo can't take in):
        // go on to one that does.
        const int undo = m_doc->availableUndoSteps();
        if (undo < m_undo || (undo > m_undo && m_canRedo))
            QMetaObject::invokeMethod(edit, undo < m_undo ? "undo" : "redo", Qt::QueuedConnection);
    }
    m_undo = m_doc->availableUndoSteps();
    m_canRedo = m_doc->isRedoAvailable();
    m_stale = false;
    apply(true);
}

void InputFormat::fix(const QString& text, const QJsonArray& found, int to)
{
    QObject* edit = m_quickDoc ? m_quickDoc->parent() : nullptr;
    if (!m_doc || !edit || m_doc->toPlainText() != text || m_doc->isRedoAvailable())
        return;
    if (found.size() != 4) {
        completeColor(text, to, edit);
        return;
    }
    const int start = found[0].toInt(), end = found[1].toInt();
    const QString close = found[2].toString(), open = found[3].toString();
    const int cursor = edit->property("cursorPosition").toInt();
    QTextCursor c(m_doc);
    c.beginEditBlock();
    c.setPosition(end);
    c.insertText(open);
    c.setPosition(start);
    c.insertText(close);
    c.endEditBlock();
    edit->setProperty("cursorPosition", cursor > start && cursor < end ? cursor + close.size() : end + close.size() + open.size());
}

void InputFormat::completeColor(const QString& text, int to, QObject* edit)
{
    if (edit->property("cursorPosition").toInt() != to || (to < text.size() && text.at(to).isLetter()))
        return;
    int start = to;
    while (start > 0 && text.at(start - 1).isLetter())
        --start;
    if (start == to || !QStringView(text).left(start).endsWith(u"[color=", Qt::CaseInsensitive))
        return;
    const QStringView typed = QStringView(text).mid(start, to - start);
    const bool closed = to < text.size() && text.at(to) == u']';
    if (!m_colors.contains(typed))
        return;
    if (!closed) {
        QTextCursor c(m_doc);
        c.beginEditBlock();
        c.setPosition(to);
        c.insertText(u"]"_s);
        c.endEditBlock();
    }
    edit->setProperty("cursorPosition", to + 1);
}

void InputFormat::scripts()
{
    // Qt Quick raises and lowers text only by document formats
    // (QQuickTextNodeEngine::addTextBlock), not layout formats. Applied once the cursor has left
    // the element and its tags hide: else [sup] is raised past the box's top while edited.
    const int n = m_doc->characterCount();
    QList<int> want(n, QTextCharFormat::AlignNormal);
    for (const Element& e : m_elements)
        if (e.script && !e.markup.isEmpty() && !shown(e)) {
            const int a = e.markup.first().second, b = e.markup.size() > 1 ? e.markup.last().first : e.end;
            std::fill(want.begin() + std::clamp(a, 0, n), want.begin() + std::clamp(b, 0, n), e.script > 0 ? QTextCharFormat::AlignSuperScript : QTextCharFormat::AlignSubScript);
        }
    QList<std::pair<std::pair<int, int>, QTextCharFormat>> changes;
    for (QTextBlock block = m_doc->begin(); block.isValid(); block = block.next()) {
        for (auto it = block.begin(); !it.atEnd(); ++it) {
            const QTextFragment fragment = it.fragment();
            const QTextCharFormat format = fragment.charFormat();
            for (int i = fragment.position(), end = i + fragment.length(); i < end;) {
                const int v = want[i];
                int j = i + 1;
                while (j < end && want[j] == v)
                    ++j;
                if (v != format.verticalAlignment()) {
                    QTextCharFormat f = format;
                    if (v == QTextCharFormat::AlignNormal)
                        f.clearProperty(QTextFormat::TextVerticalAlignment);
                    else
                        f.setVerticalAlignment(QTextCharFormat::VerticalAlignment(v));
                    changes.append({ { i, j }, f });
                }
                i = j;
            }
        }
    }
    if (changes.isEmpty() || m_doc->isRedoAvailable())
        return;
    // Joined to the edit that called for it, so undo takes both back; none if there's nothing to
    // undo.
    QTextCursor c(m_doc);
    const bool join = m_doc->isUndoAvailable();
    if (join)
        c.joinPreviousEditBlock();
    else {
        m_doc->setUndoRedoEnabled(false);
        c.beginEditBlock();
    }
    for (const auto& [at, f] : changes) {
        c.setPosition(at.first);
        c.setPosition(at.second, QTextCursor::KeepAnchor);
        c.setCharFormat(f);
    }
    c.endEditBlock();
    if (!join)
        m_doc->setUndoRedoEnabled(true);
}

void InputFormat::parse(int from, int to)
{
    m_runs.clear();
    m_elements.clear();
    m_fix = {};
    QVariantList open;
    QJsonObject marks;
    if ((m_preview || m_fixes) && m_analysisFn.isCallable() && !m_text.isEmpty()) {
        const QJsonObject found = QJsonDocument::fromJson(m_analysisFn.call({ m_text, from, to }).toString().toUtf8()).object();
        marks = found[u"marks"].toObject();
        m_fix = found[u"fix"].toArray();
        open = found[u"open"].toArray().toVariantList();
    }
    if (open != m_open) {
        m_open = open;
        emit openTagsChanged();
    }
    if (!m_preview)
        return;
    const QColor text = textColor();
    const QColor linkColor = QGuiApplication::palette().color(QPalette::Link);
    for (const QJsonValue& v : marks[u"runs"].toArray()) {
        const QJsonObject r = v.toObject();
        const QJsonObject s = r[u"style"].toObject();
        QTextCharFormat f;
        if (s[u"bold"].toBool())
            f.setFontWeight(QFont::Bold);
        if (s[u"italic"].toBool())
            f.setFontItalic(true);
        if (s[u"underline"].toBool())
            f.setFontUnderline(true);
        if (s[u"strike"].toBool())
            f.setFontStrikeOut(true);
        if (s[u"big"].toBool())
            f.setProperty(QTextFormat::FontSizeAdjustment, 1);
        const QString link = s[u"link"].toString();
        QColor color = s[u"color"].toString().isEmpty() ? (link.isEmpty() ? QColor() : linkColor) : QColor(s[u"color"].toString());
        if (s[u"spoiler"].toBool()) {
            QColor patch = text;
            patch.setAlphaF(0.12f);
            f.setBackground(patch);
            if (!color.isValid())
                color = text;
            color.setAlphaF(0.55f);
        }
        if (color.isValid())
            f.setForeground(color);
        m_runs.append({ r[u"at"][u"start"].toInt(), r[u"at"][u"end"].toInt(), f, link });
    }
    for (const QJsonValue& v : marks[u"elements"].toArray()) {
        const QJsonObject e = v.toObject();
        Element element { e[u"whole"][u"start"].toInt(), e[u"whole"][u"end"].toInt(), {}, e[u"image"].toString(), e[u"spoiler"].toBool(), e[u"script"].toInt() };
        for (const QJsonValue& m : e[u"markup"].toArray())
            element.markup.append({ m[u"start"].toInt(), m[u"end"].toInt() });
        m_elements.append(element);
    }
}

void InputFormat::checkSpelling()
{
    m_wrong.clear();
    static const QRegularExpression command(u"^/(?!me(?!\\w))"_s);
    if (!m_spellcheck || command.match(m_text).hasMatch())
        return;
    // Names in tags and addresses aren't dictionary words.
    static const QRegularExpression tokens(uR"((?i)\[(?:e?icon|user|session|channel)(?:=[^\]]*)?\][^\[]*|[\w+.-]+://[^\s\[\]]*|[\p{L}\p{M}\p{N}_]+(?:['’][\p{L}\p{M}\p{N}_]+)*)"_s);
    for (const QRegularExpressionMatch& m : tokens.globalMatch(m_text)) {
        const QString word = m.captured();
        if (word.front().isLetter() && !word.contains(u"://") && !m_tags.contains(word, Qt::CaseInsensitive) && Spell::misspelled(m_language, word))
            m_wrong.append({ int(m.capturedStart()), int(m.capturedEnd()) });
    }
}

QVariantMap InputFormat::misspelling(int position) const
{
    for (const auto& [start, end] : m_wrong)
        if (position >= start && position <= end)
            return { { u"start"_s, start }, { u"end"_s, end }, { u"word"_s, m_text.mid(start, end - start) } };
    return {};
}

void InputFormat::replace(int start, int end, const QString& text)
{
    if (!m_doc)
        return;
    QTextCursor c(m_doc);
    c.setPosition(start);
    c.setPosition(end, QTextCursor::KeepAnchor);
    c.insertText(text);
}

bool InputFormat::touches(int start, int end) const
{
    return std::min({ m_cursor, m_selStart, m_selEnd }) <= end && std::max({ m_cursor, m_selStart, m_selEnd }) >= start;
}

int InputFormat::dimmedFrom() const
{
    return dimmedLength() > 0 ? m_cursor : -1;
}

int InputFormat::dimmedLength() const
{
    if (!m_fixes || !m_preview || m_cursor != m_selStart || m_cursor != m_selEnd || m_cursor >= m_text.size())
        return 0;
    static const QRegularExpression tag(u"^\\[/?\\w+(?:=[^\\]]*)?\\]"_s);
    const auto match = tag.match(QStringView(m_text).mid(m_cursor).toString());
    return match.hasMatch() ? match.capturedLength() : 0;
}

void InputFormat::apply(bool all)
{
    if (!m_doc)
        return;
    scripts();
    const int n = m_doc->characterCount();
    QList<bool> shown(m_elements.size());
    QList<std::pair<int, int>> redo;
    for (int i = 0; i < m_elements.size(); ++i) {
        const Element& e = m_elements[i];
        shown[i] = this->shown(e);
        if (!all && shown[i] != m_shown.value(i))
            redo.append({ e.start, e.end });
    }
    m_shown = shown;
    const int dim = dimmedFrom();
    const int dimEnd = dim + dimmedLength();
    if (!all && (dim != m_dim || dimEnd != m_dimEnd))
        redo.append({ std::min(dim < 0 ? n : dim, m_dim < 0 ? n : m_dim), n });
    m_dim = dim;
    m_dimEnd = dimEnd;
    if (!all && redo.isEmpty())
        return;

    QList<int> mine(n, 0);
    auto fill = [&](int a, int b, int id) { std::fill(mine.begin() + std::clamp(a, 0, n), mine.begin() + std::clamp(b, 0, n), id); };
    for (int i = 0; i < m_runs.size(); ++i)
        fill(m_runs[i].start, m_runs[i].end, i + 1);
    QVariantList images;
    for (int i = 0; i < m_elements.size(); ++i) {
        const Element& e = m_elements[i];
        if (shown[i])
            continue;
        for (const auto& [a, b] : e.markup)
            fill(a, b, kHidden);
        if (e.script > 0 && !e.markup.isEmpty() && e.markup.first().first >= 0 && e.markup.first().first < n)
            mine[e.markup.first().first] = kRoom;
        if (!e.image.isEmpty() && e.start < n) {
            mine[e.start] = kPlaceholder;
            images.append(QVariantMap { { QStringLiteral("at"), e.start }, { QStringLiteral("source"), e.image }, { QStringLiteral("spoiler"), e.spoiler } });
        }
    }

    if (dim >= 0) {
        fill(dim, dimEnd, kDim);
        static const QRegularExpression more(u"^(?:\\[/\\w+\\])+"_s);
        const auto m = more.match(QStringView(m_text).mid(dimEnd).toString());
        if (m.hasMatch())
            fill(dimEnd, dimEnd + int(m.capturedLength()), kHidden);
    }

    QList<bool> wrong(n, false);
    for (const auto& [a, b] : m_wrong)
        std::fill(wrong.begin() + std::clamp(a, 0, n), wrong.begin() + std::clamp(b, 0, n), true);

    QList<QTextCharFormat> formats { QTextCharFormat() };
    for (const Run& r : m_runs)
        formats.append(r.format);
    bool changed = false;
    for (QTextBlock block = m_doc->begin(); block.isValid(); block = block.next()) {
        const int a = block.position(), b = a + block.length();
        if (all || std::any_of(redo.begin(), redo.end(), [&](const auto& r) { return r.first < b && r.second >= a; }))
            changed |= applyBlock(block, mine, wrong, formats);
    }
    if (QObject* edit = m_quickDoc ? m_quickDoc->parent() : nullptr; changed && edit)
        QMetaObject::invokeMethod(edit, "updateSize");
    if (images != m_images) {
        m_images = images;
        emit imagesChanged();
    }
    if (changed)
        emit laidOut();
}

bool InputFormat::applyBlock(const QTextBlock& block, const QList<int>& mine, const QList<bool>& wrong, const QList<QTextCharFormat>& formats)
{
    QTextLayout* layout = block.layout();
    const QList<QTextLayout::FormatRange> old = layout->formats();
    const int at = block.position(), length = block.length() - 1;
    if (old.isEmpty() && std::all_of(mine.begin() + at, mine.begin() + at + length, [](int id) { return id == 0; })
        && std::none_of(wrong.begin() + at, wrong.begin() + at + length, [](bool w) { return w; }))
        return false;

    // The input method's formats stay on its composed text, ours move past it (as QSyntaxHighlighter).
    const int composing = layout->preeditAreaPosition(), composed = int(layout->preeditAreaText().size());
    QList<QTextLayout::FormatRange> ranges;
    if (composed > 0)
        std::copy_if(old.begin(), old.end(), std::back_inserter(ranges), [&](const auto& r) { return r.start >= composing && r.start + r.length <= composing + composed; });

    // Raised/lowered text: Qt Quick strikes it at the height of the text around it. Chat strikes
    // with characters (bbcode::Renderer::struck_script), which the input can't add.
    QList<bool> raised(length, false);
    for (auto it = block.begin(); !it.atEnd(); ++it)
        if (const QTextFragment fr = it.fragment(); fr.charFormat().verticalAlignment() != QTextCharFormat::AlignNormal)
            std::fill(raised.begin() + std::clamp(fr.position() - at, 0, length), raised.begin() + std::clamp(fr.position() - at + fr.length(), 0, length), true);

    static const QTextCharFormat hidden = hiddenFormat();
    for (int i = 0; i < length;) {
        const int id = mine[at + i];
        int j = i + 1;
        while (j < length && mine[at + j] == id && raised[j] == raised[i] && wrong[at + j] == wrong[at + i])
            ++j;
        QTextCharFormat f;
        if (id == kHidden) {
            f = hidden;
        } else if (id == kDim) {
            QColor c = textColor();
            c.setAlphaF(0.45f);
            f.setForeground(c);
        } else if (id == kRoom) {
            // Room above for raised text, which Qt doesn't make (as bbcode::SUP_ROOM): a tall
            // character of the text's font (the blank one has no height).
            f.setForeground(Qt::transparent);
            f.setProperty(QTextFormat::FontPixelSize, qRound(QFontInfo(m_doc->defaultFont()).pixelSize() * 1.6));
            f.setFontLetterSpacingType(QFont::PercentageSpacing);
            f.setFontLetterSpacing(1);
        } else if (id == kPlaceholder) {
            // FCQ Square's glyphs are one em wide and tall; Qt's scaled width falls 1/64 px short,
            // adding up along a row of eicons: letter spacing makes up for it.
            const int side = imageSide();
            QFont square(helperFont("fcq-square.ttf"));
            square.setPixelSize(side);
            f.setFontFamilies(QStringList { square.family() });
            f.setProperty(QTextFormat::FontPixelSize, side);
            f.setFontLetterSpacingType(QFont::AbsoluteSpacing);
            f.setFontLetterSpacing(side - QFontMetricsF(square).horizontalAdvance(block.text().at(i)));
            f.setForeground(Qt::transparent);
        } else {
            f = formats.value(id);
            if (raised[i])
                f.setFontStrikeOut(false);
            if (wrong[at + i]) {
                // Wavy only on the GPU: Qt Quick's software renderer draws it straight.
                f.setUnderlineStyle(QTextCharFormat::SpellCheckUnderline);
                f.setUnderlineColor(Qt::red);
            }
        }
        if (id != 0 || wrong[at + i]) {
            const bool after = composed > 0 && i >= composing, across = composed > 0 && !after && j > composing;
            ranges.append({ after ? i + composed : i, across ? j - i + composed : j - i, f });
        }
        i = j;
    }
    if (ranges == old)
        return false;
    layout->setFormats(ranges);
    // Relayout without the document announcing a change: no text-item signal.
    m_doc->markContentsDirty(at, block.length());
    emit m_doc->documentLayout()->updateBlock(block);
    return true;
}

QColor InputFormat::textColor() const
{
    QObject* edit = m_quickDoc ? m_quickDoc->parent() : nullptr;
    return edit ? edit->property("color").value<QColor>() : QColor(Qt::black);
}

QString InputFormat::linkAt(int position) const
{
    for (const Run& r : m_runs)
        if (position >= r.start && position < r.end)
            return r.link;
    return {};
}


void fcq_register_input_format()
{
    qmlRegisterType<InputFormat>("fcq.native", 1, 0, "InputFormat");
    helperFont("fcq-square.ttf"); // for bbcode.rs's placeholders
}
