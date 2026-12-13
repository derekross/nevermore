#include "nevermore/cpp/clipboard.h"

#include <QtCore/QDateTime>
#include <QtCore/QDir>
#include <QtCore/QFileInfo>
#include <QtCore/QJsonArray>
#include <QtCore/QJsonDocument>
#include <QtCore/QMimeData>
#include <QtCore/QUrl>
#include <QtGui/QClipboard>
#include <QtGui/QGuiApplication>
#include <QtGui/QImage>

namespace nevermore {
QString clipboard_media(const QString& dir) {
    QJsonArray out;
    const QMimeData* data = QGuiApplication::clipboard()->mimeData();
    if (!data) return QStringLiteral("[]");
    static const QStringList media = {"jpg", "jpeg", "png", "gif", "webp", "avif", "mp4", "webm", "mov", "m4v"};
    if (data->hasUrls()) {
        for (const QUrl& url : data->urls()) {
            const QFileInfo f(url.toLocalFile());
            if (url.isLocalFile() && f.isFile() && media.contains(f.suffix().toLower())) out.append(f.absoluteFilePath());
        }
    }
    if (out.isEmpty() && data->hasImage()) {
        const QImage image = qvariant_cast<QImage>(data->imageData());
        if (!image.isNull()) {
            QDir().mkpath(dir);
            const QString path = QDir(dir).filePath(
                QStringLiteral("pasted-%1.png").arg(QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss-zzz"))));
            if (image.save(path, "PNG")) out.append(path);
        }
    }
    return QString::fromUtf8(QJsonDocument(out).toJson(QJsonDocument::Compact));
}
}
