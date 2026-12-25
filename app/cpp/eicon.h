// One clock for all eicons: QML's AnimatedImage runs a timer per image and those drift apart.
// Avatars and still eicons are the same item with one frame, so they're never refetched on
// relayout.
#pragma once

#include <QtCore/QUrl>
#include <QtQuick/QQuickPaintedItem>

#include <memory>

struct EiconFrames;

class EiconImage : public QQuickPaintedItem {
    Q_OBJECT
    Q_PROPERTY(QUrl source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(QSize frameSize READ frameSize NOTIFY frameSizeChanged)

public:
    explicit EiconImage(QQuickItem* parent = nullptr);
    ~EiconImage() override;

    QUrl source() const { return m_source; }
    void setSource(const QUrl& source);
    QSize frameSize() const;

    void paint(QPainter* painter) override;
    void componentComplete() override;
    void itemChange(ItemChange change, const ItemChangeData& value) override;

    void loaded();
    qint64 advance(qint64 now);

signals:
    void sourceChanged();
    void frameSizeChanged();

private:
    void load();
    bool ready() const;

    QUrl m_source;
    QUrl m_loaded;
    int m_side = 0;
    std::shared_ptr<EiconFrames> m_frames;
    int m_frame = -1;
};

void fcq_register_eicon_image();
