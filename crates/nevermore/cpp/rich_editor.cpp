#include "nevermore/cpp/rich_editor.h"

#include <QtCore/QStringList>
#include <QtGui/QFont>
#include <QtGui/QTextBlock>
#include <QtGui/QTextCharFormat>
#include <QtGui/QTextImageFormat>
#include <QtGui/QTextList>
#include <QtGui/QTextListFormat>
#include <QtQml/qqml.h>

namespace nevermore_editor {
namespace ops {

QTextCursor select(QTextDocument* doc, int start, int end, bool wordIfEmpty)
{
    QTextCursor c(doc);
    const int last = qMax(0, doc->characterCount() - 1);
    c.setPosition(qBound(0, qMin(start, end), last));
    c.setPosition(qBound(0, qMax(start, end), last), QTextCursor::KeepAnchor);
    if (!c.hasSelection() && wordIfEmpty)
        c.select(QTextCursor::WordUnderCursor);
    return c;
}

// The format the whole selection shares (the start's, as editors do).
static QTextCharFormat formatAt(const QTextCursor& c)
{
    QTextCursor at(c);
    at.setPosition(c.selectionStart());
    if (c.hasSelection())
        at.movePosition(QTextCursor::NextCharacter);
    return at.charFormat();
}

void toggleBold(QTextCursor c)
{
    if (!c.hasSelection()) return;
    QTextCharFormat f;
    f.setFontWeight(formatAt(c).fontWeight() >= QFont::DemiBold ? QFont::Normal : QFont::Bold);
    c.mergeCharFormat(f);
}

void toggleItalic(QTextCursor c)
{
    if (!c.hasSelection()) return;
    QTextCharFormat f;
    f.setFontItalic(!formatAt(c).fontItalic());
    c.mergeCharFormat(f);
}

void toggleStrike(QTextCursor c)
{
    if (!c.hasSelection()) return;
    QTextCharFormat f;
    f.setFontStrikeOut(!formatAt(c).fontStrikeOut());
    c.mergeCharFormat(f);
}

void toggleCode(QTextCursor c)
{
    if (!c.hasSelection()) return;
    QTextCharFormat f = formatAt(c);
    if (f.fontFixedPitch()) {
        f.clearProperty(QTextFormat::FontFixedPitch);
        f.clearProperty(QTextFormat::FontFamilies);
        c.setCharFormat(f);
    } else {
        QTextCharFormat on;
        on.setFontFixedPitch(true);
        on.setFontFamilies(QStringList{QStringLiteral("monospace")});
        c.mergeCharFormat(on);
    }
}

void setHeading(QTextCursor c, int level)
{
    level = qBound(0, level, 6);
    QTextCursor b(c);
    b.beginEditBlock();
    const int end = c.selectionEnd();
    b.setPosition(c.selectionStart());
    while (true) {
        QTextBlockFormat bf = b.blockFormat();
        bf.setHeadingLevel(level);
        b.setBlockFormat(bf);
        // How a heading looks (the same as Qt's Markdown reader shows it).
        QTextCursor whole(b.block());
        whole.movePosition(QTextCursor::EndOfBlock, QTextCursor::KeepAnchor);
        QTextCharFormat cf;
        cf.setProperty(QTextFormat::FontSizeAdjustment, level > 0 ? qMax(0, 4 - level) : 0);
        cf.setFontWeight(level > 0 ? QFont::Bold : QFont::Normal);
        whole.mergeCharFormat(cf);
        if (b.block().position() + b.block().length() > end || !b.movePosition(QTextCursor::NextBlock))
            break;
    }
    b.endEditBlock();
}

void toggleList(QTextCursor c, bool numbered)
{
    const auto style = numbered ? QTextListFormat::ListDecimal : QTextListFormat::ListDisc;
    QTextList* list = c.currentList();
    c.beginEditBlock();
    if (list && list->format().style() == style) {
        // Off: the selected blocks leave the list.
        QTextCursor b(c);
        const int end = c.selectionEnd();
        b.setPosition(c.selectionStart());
        while (true) {
            if (QTextList* l = b.currentList()) {
                l->remove(b.block());
                QTextBlockFormat bf = b.blockFormat();
                bf.setIndent(0);
                b.setBlockFormat(bf);
            }
            if (b.block().position() + b.block().length() > end || !b.movePosition(QTextCursor::NextBlock))
                break;
        }
    } else if (list) {
        QTextListFormat lf = list->format();
        lf.setStyle(style);
        list->setFormat(lf);
    } else {
        QTextListFormat lf;
        lf.setStyle(style);
        c.createList(lf);
    }
    c.endEditBlock();
}

void toggleQuote(QTextCursor c)
{
    const bool on = c.blockFormat().property(QTextFormat::BlockQuoteLevel).toInt() == 0;
    QTextCursor b(c);
    b.beginEditBlock();
    const int end = c.selectionEnd();
    b.setPosition(c.selectionStart());
    while (true) {
        QTextBlockFormat bf = b.blockFormat();
        bf.setProperty(QTextFormat::BlockQuoteLevel, on ? 1 : 0);
        bf.setLeftMargin(on ? 24 : 0);
        b.setBlockFormat(bf);
        if (b.block().position() + b.block().length() > end || !b.movePosition(QTextCursor::NextBlock))
            break;
    }
    b.endEditBlock();
}

void setLink(QTextCursor c, const QString& url, const QColor& color)
{
    const QString u = url.trimmed();
    if (u.isEmpty()) {
        if (!c.hasSelection()) return;
        QTextCharFormat f = formatAt(c);
        f.setAnchor(false);
        f.clearProperty(QTextFormat::AnchorHref);
        f.clearProperty(QTextFormat::ForegroundBrush);
        f.clearProperty(QTextFormat::TextUnderlineStyle);
        c.setCharFormat(f);
        return;
    }
    QTextCharFormat f;
    f.setAnchor(true);
    f.setAnchorHref(u);
    f.setForeground(color);
    if (c.hasSelection()) {
        c.mergeCharFormat(f);
    } else {
        c.insertText(u, f);
        // Typing on after it isn't part of the link.
        c.setCharFormat(QTextCharFormat());
    }
}

void insertImage(QTextCursor c, const QString& url, const QString& alt)
{
    QTextImageFormat f;
    f.setName(url);
    f.setProperty(QTextFormat::ImageAltText, alt);
    f.setMaximumWidth(QTextLength(QTextLength::PercentageLength, 100));
    // A new line that's plain text (not inside a list, heading or quote).
    const auto plainLine = [](QTextCursor& at) {
        at.insertBlock(QTextBlockFormat(), QTextCharFormat());
        if (QTextList* l = at.currentList()) l->remove(at.block());
        at.setBlockFormat(QTextBlockFormat());
    };
    c.beginEditBlock();
    if (c.hasSelection()) c.removeSelectedText();
    // On a line of its own.
    if (c.positionInBlock() > 0 || c.currentList() || c.blockFormat().headingLevel() > 0) plainLine(c);
    c.insertImage(f);
    plainLine(c);
    c.endEditBlock();
}

}

#ifndef RICH_EDITOR_OPS_ONLY
void RichEditor::setDocument(QQuickTextDocument* doc)
{
    if (doc == m_doc) return;
    if (m_doc && m_doc->textDocument())
        disconnect(m_doc->textDocument(), nullptr, this, nullptr);
    m_doc = doc;
    if (QTextDocument* d = this->doc())
        connect(d, &QTextDocument::contentsChanged, this, &RichEditor::update);
    emit documentChanged();
    update();
}

QTextCursor RichEditor::cursor(bool wordIfEmpty) const
{
    return ops::select(doc(), m_start, m_end, wordIfEmpty);
}

void RichEditor::done()
{
    update();
    emit edited();
}

void RichEditor::toggleBold() { if (doc()) { ops::toggleBold(cursor(true)); done(); } }
void RichEditor::toggleItalic() { if (doc()) { ops::toggleItalic(cursor(true)); done(); } }
void RichEditor::toggleStrike() { if (doc()) { ops::toggleStrike(cursor(true)); done(); } }
void RichEditor::toggleCode() { if (doc()) { ops::toggleCode(cursor(true)); done(); } }
void RichEditor::setHeading(int level) { if (doc()) { ops::setHeading(cursor(false), level); done(); } }
void RichEditor::toggleBulletList() { if (doc()) { ops::toggleList(cursor(false), false); done(); } }
void RichEditor::toggleNumberedList() { if (doc()) { ops::toggleList(cursor(false), true); done(); } }
void RichEditor::toggleQuote() { if (doc()) { ops::toggleQuote(cursor(false)); done(); } }
void RichEditor::setLink(const QString& url) { if (doc()) { ops::setLink(cursor(false), url, m_linkColor); done(); } }
void RichEditor::insertImage(const QString& url, const QString& alt) { if (doc()) { ops::insertImage(cursor(false), url, alt); done(); } }

QString RichEditor::selectedText() const
{
    if (!doc()) return QString();
    return cursor(false).selectedText().replace(QChar::ParagraphSeparator, QLatin1Char(' '));
}

void RichEditor::update()
{
    QTextDocument* d = doc();
    if (!d) return;
    const QTextCursor c = cursor(false);
    const QTextCharFormat f = ops::select(d, m_start, m_end, false).hasSelection()
        ? [&] { QTextCursor at(d); at.setPosition(c.selectionStart()); at.movePosition(QTextCursor::NextCharacter); return at.charFormat(); }()
        : c.charFormat();
    const QTextBlockFormat bf = c.blockFormat();
    const QTextList* list = c.currentList();
    m_bold = f.fontWeight() >= QFont::DemiBold && bf.headingLevel() == 0;
    m_italic = f.fontItalic();
    m_strike = f.fontStrikeOut();
    m_code = f.fontFixedPitch();
    m_heading = bf.headingLevel();
    m_bullet = list && list->format().style() == QTextListFormat::ListDisc;
    m_numbered = list && list->format().style() == QTextListFormat::ListDecimal;
    m_quote = bf.property(QTextFormat::BlockQuoteLevel).toInt() > 0;
    m_link = f.isAnchor() ? f.anchorHref() : QString();
    emit formatChanged();
}

#endif
}

namespace nevermore {
#ifndef RICH_EDITOR_OPS_ONLY
void register_rich_editor()
{
    qmlRegisterType<nevermore_editor::RichEditor>("app.nevermore.editor", 1, 0, "RichEditor");
}
#endif
}
