#pragma once
// Formatting for the article editor's visual (WYSIWYG) mode: QML's TextArea
// edits a QTextDocument shown from Markdown and read back as Markdown, but
// it can't set headings, lists or quotes itself. RichEditor does, on the
// TextArea's textDocument, for the current selection.

#include <QtCore/QObject>
#include <QtCore/QString>
#include <QtGui/QColor>
#include <QtGui/QTextCursor>
#include <QtGui/QTextDocument>
#include <QtQuick/QQuickTextDocument>

namespace nevermore_editor {

// The edits themselves, on a plain QTextDocument (tested without QML).
namespace ops {
QTextCursor select(QTextDocument* doc, int start, int end, bool wordIfEmpty);
void toggleBold(QTextCursor c);
void toggleItalic(QTextCursor c);
void toggleStrike(QTextCursor c);
void toggleCode(QTextCursor c);
void setHeading(QTextCursor c, int level);
void toggleList(QTextCursor c, bool numbered);
void toggleQuote(QTextCursor c);
void setLink(QTextCursor c, const QString& url, const QColor& color);
void insertImage(QTextCursor c, const QString& url, const QString& alt);
}

class RichEditor;
}

namespace nevermore {
// Register RichEditor with QML (app.nevermore.editor 1.0).
void register_rich_editor();
}

namespace nevermore_editor {

class RichEditor : public QObject {
    Q_OBJECT
    Q_PROPERTY(QQuickTextDocument* document READ document WRITE setDocument NOTIFY documentChanged)
    Q_PROPERTY(int selectionStart MEMBER m_start WRITE setSelectionStart NOTIFY selectionChanged)
    Q_PROPERTY(int selectionEnd MEMBER m_end WRITE setSelectionEnd NOTIFY selectionChanged)
    Q_PROPERTY(QColor linkColor MEMBER m_linkColor NOTIFY selectionChanged)
    Q_PROPERTY(bool bold READ bold NOTIFY formatChanged)
    Q_PROPERTY(bool italic READ italic NOTIFY formatChanged)
    Q_PROPERTY(bool strike READ strike NOTIFY formatChanged)
    Q_PROPERTY(bool code READ code NOTIFY formatChanged)
    Q_PROPERTY(int heading READ heading NOTIFY formatChanged)
    Q_PROPERTY(bool bulletList READ bulletList NOTIFY formatChanged)
    Q_PROPERTY(bool numberedList READ numberedList NOTIFY formatChanged)
    Q_PROPERTY(bool quote READ quote NOTIFY formatChanged)
    Q_PROPERTY(QString link READ link NOTIFY formatChanged)

public:
    explicit RichEditor(QObject* parent = nullptr) : QObject(parent) {}

    QQuickTextDocument* document() const { return m_doc; }
    void setDocument(QQuickTextDocument* doc);
    void setSelectionStart(int v) { if (v != m_start) { m_start = v; emit selectionChanged(); update(); } }
    void setSelectionEnd(int v) { if (v != m_end) { m_end = v; emit selectionChanged(); update(); } }

    bool bold() const { return m_bold; }
    bool italic() const { return m_italic; }
    bool strike() const { return m_strike; }
    bool code() const { return m_code; }
    int heading() const { return m_heading; }
    bool bulletList() const { return m_bullet; }
    bool numberedList() const { return m_numbered; }
    bool quote() const { return m_quote; }
    QString link() const { return m_link; }

    Q_INVOKABLE void toggleBold();
    Q_INVOKABLE void toggleItalic();
    Q_INVOKABLE void toggleStrike();
    Q_INVOKABLE void toggleCode();
    Q_INVOKABLE void setHeading(int level);
    Q_INVOKABLE void toggleBulletList();
    Q_INVOKABLE void toggleNumberedList();
    Q_INVOKABLE void toggleQuote();
    // An empty url removes the link. With nothing selected, the url is
    // inserted as the link's text.
    Q_INVOKABLE void setLink(const QString& url);
    Q_INVOKABLE void insertImage(const QString& url, const QString& alt);
    // The selected text (plain), for a link dialog.
    Q_INVOKABLE QString selectedText() const;

signals:
    void documentChanged();
    void selectionChanged();
    void formatChanged();
    // After an edit: the document changed (the TextArea's text follows).
    void edited();

private:
    QTextDocument* doc() const { return m_doc ? m_doc->textDocument() : nullptr; }
    QTextCursor cursor(bool wordIfEmpty) const;
    void done();
    void update();

    QQuickTextDocument* m_doc = nullptr;
    int m_start = 0;
    int m_end = 0;
    QColor m_linkColor = QColor(QStringLiteral("#4ea1ff"));
    bool m_bold = false, m_italic = false, m_strike = false, m_code = false;
    int m_heading = 0;
    bool m_bullet = false, m_numbered = false, m_quote = false;
    QString m_link;
};

}
