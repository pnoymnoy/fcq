// BBCode shown formatted as it's typed, tags hidden except around the cursor, misspellings
// squiggled.
#pragma once

#include <QtCore/QJsonArray>
#include <QtCore/QObject>
#include <QtCore/QPointer>
#include <QtCore/QVariantList>
#include <QtCore/QVariantMap>
#include <QtGui/QTextCharFormat>
#include <QtQml/QJSValue>
#include <QtQuick/QQuickTextDocument>

class InputFormat : public QObject {
    Q_OBJECT
    Q_PROPERTY(QQuickTextDocument* document READ document WRITE setDocument NOTIFY documentChanged)
    Q_PROPERTY(bool preview READ preview WRITE setPreview NOTIFY previewChanged)
    Q_PROPERTY(bool fixes READ fixes WRITE setFixes NOTIFY fixesChanged)
    Q_PROPERTY(bool spellcheck READ spellcheck WRITE setSpellcheck NOTIFY spellcheckChanged)
    Q_PROPERTY(QString spellLanguage MEMBER m_language WRITE setSpellLanguage)
    Q_PROPERTY(QStringList tags MEMBER m_tags)
    /// A function (text, from, to) returning ChatClient.inputAnalysis's JSON: marks, the fix for
    /// what was typed at `from..to` (-1: none), open tags.
    Q_PROPERTY(QJSValue analysis READ analysis WRITE setAnalysis)
    Q_PROPERTY(QStringList colors MEMBER m_colors)
    Q_PROPERTY(QVariantList openTags READ openTags NOTIFY openTagsChanged)
    Q_PROPERTY(int cursorPosition MEMBER m_cursor WRITE setCursorPosition NOTIFY cursorChanged)
    Q_PROPERTY(int selectionStart MEMBER m_selStart WRITE setSelectionStart NOTIFY cursorChanged)
    Q_PROPERTY(int selectionEnd MEMBER m_selEnd WRITE setSelectionEnd NOTIFY cursorChanged)
    Q_PROPERTY(QVariantList images READ images NOTIFY imagesChanged)
    Q_PROPERTY(int imageSide READ imageSide CONSTANT)

public:
    explicit InputFormat(QObject* parent = nullptr);
    ~InputFormat() override;

    QQuickTextDocument* document() const { return m_quickDoc; }
    void setDocument(QQuickTextDocument* document);
    bool preview() const { return m_preview; }
    void setPreview(bool on);
    bool fixes() const { return m_fixes; }
    void setFixes(bool on);
    bool spellcheck() const { return m_spellcheck; }
    void setSpellcheck(bool on);
    void setSpellLanguage(const QString& language);
    QJSValue analysis() const { return m_analysisFn; }
    void setAnalysis(const QJSValue& f);
    QVariantList openTags() const { return m_open; }
    void setCursorPosition(int position);
    void setSelectionStart(int position);
    void setSelectionEnd(int position);
    QVariantList images() const { return m_images; }
    static int imageSide() { return 50; }

    Q_INVOKABLE QString linkAt(int position) const;
    Q_INVOKABLE int dimmedFrom() const;
    Q_INVOKABLE void refresh();
    Q_INVOKABLE QVariantMap misspelling(int position) const;
    Q_INVOKABLE void replace(int start, int end, const QString& text);

signals:
    void documentChanged();
    void previewChanged();
    void fixesChanged();
    void spellcheckChanged();
    void cursorChanged();
    void imagesChanged();
    void openTagsChanged();
    void laidOut();

private:
    int dimmedLength() const;
    struct Run {
        int start, end;
        QTextCharFormat format;
        QString link;
    };
    struct Element {
        int start, end;
        QList<std::pair<int, int>> markup;
        QString image;
        bool spoiler;
        int script;
    };

    QTextDocument* textDocument() const;
    QColor textColor() const;
    void attach();
    void detach();
    void contentsChanged();
    void parse(int from, int to);
    void checkSpelling();
    bool touches(int start, int end) const;
    bool shown(const Element& e) const { return touches(e.start, e.end); }
    void scripts();
    void fix(const QString& text, const QJsonArray& found, int to);
    void completeColor(const QString& text, int to, QObject* edit);
    void apply(bool all);
    bool applyBlock(const class QTextBlock& block, const QList<int>& mine, const QList<bool>& wrong, const QList<QTextCharFormat>& formats);

    QPointer<QQuickTextDocument> m_quickDoc;
    QPointer<QTextDocument> m_doc;
    bool m_preview = false, m_fixes = false, m_spellcheck = false;
    QJSValue m_analysisFn;
    QStringList m_colors;
    QString m_language;
    QStringList m_tags;
    QList<std::pair<int, int>> m_wrong;
    QVariantList m_open;
    QJsonArray m_fix;
    std::pair<int, int> m_typed { -1, -1 };
    int m_undo = 0;
    bool m_canRedo = false;
    int m_cursor = 0, m_selStart = 0, m_selEnd = 0;
    bool m_stale = true;
    QString m_text;
    QList<Run> m_runs;
    QList<Element> m_elements;
    QList<bool> m_shown;
    int m_dim = -1;
    int m_dimEnd = -1;
    QVariantList m_images;
};

void fcq_register_input_format();
