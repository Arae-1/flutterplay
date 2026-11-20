// SPDX-License-Identifier: GPL-3.0-or-later
// The spike of slice S1: six questions about cxx-qt 0.10.0 (RUST_PLAN.md, section 34.2). Each case is the evidence for one answer.
#include "spiketypes.h"

#include <QAbstractItemModelTester>
#include <QImage>
#include <QMetaEnum>
#include <QPointer>
#include <QQmlComponent>
#include <QQuickAsyncImageProvider>
#include <QQuickImageResponse>
#include <QQuickItem>
#include <QQuickTextureFactory>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>
#include <QTimer>

namespace
{
/// Question 5: the C++ side of the cover provider. It holds no logic: it asks Rust for the bytes and gives the image to Qt Quick.
class SpikeResponse : public QQuickImageResponse
{
public:
    explicit SpikeResponse(const QString &id)
    {
        const QByteArray bytes(Araeplay::Spike::spike_cover_bytes(id));
        m_image = QImage::fromData(bytes, "PPM");
        QTimer::singleShot(0, this, &QQuickImageResponse::finished);
    }
    QQuickTextureFactory *textureFactory() const override { return QQuickTextureFactory::textureFactoryForImage(m_image); }

private:
    QImage m_image;
};

class SpikeProvider : public QQuickAsyncImageProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &) override { return new SpikeResponse(id); }
};
} // namespace

class TestS1Spike : public QObject
{
    Q_OBJECT

private:
    /// Load the probe file. The engine owns the provider.
    QObject *load(QQmlEngine &engine, QQmlComponent &component)
    {
        engine.addImageProvider(QStringLiteral("spike"), new SpikeProvider);
        component.loadFromModule("local.arae.araeplay.spike", "SpikeProbe");
        if (!component.isReady()) {
            qWarning() << component.errorString();
            return nullptr;
        }
        return component.create();
    }

private Q_SLOTS:
    /// Answer 1: yes. A Rust object is a QML singleton through QML_FOREIGN and a C++ create().
    void aRustObjectIsASingletonWithACreateFunction()
    {
        Araeplay::SpikeSingleton singleton;
        SpikeSingletonForeign::instance = &singleton;
        QQmlEngine engine;
        QQmlComponent component(&engine);
        std::unique_ptr<QObject> root(load(engine, component));
        QVERIFY(root);
        QCOMPARE(root->property("singletonValue").toInt(), 0);
        QVERIFY(!root->property("running").toBool());
        int result = 0;
        QVERIFY(QMetaObject::invokeMethod(root.get(), "bump", Q_RETURN_ARG(int, result), Q_ARG(int, 5)));
        QCOMPARE(result, 5);
        QCOMPARE(singleton.property("value").toInt(), 5);
        QCOMPARE(root->property("singletonValue").toInt(), 5);
        QVERIFY(root->property("running").toBool());
        root.reset();
        SpikeSingletonForeign::instance = nullptr;
    }

    /// Answer 2: yes. The model uses begin_insert_rows, begin_remove_rows, and begin_move_rows. The Qt model tester finds no error.
    void aRustListModelReportsInsertRemoveAndMove()
    {
        Araeplay::SpikeRows model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moved(&model, &QAbstractItemModel::rowsMoved);
        QMetaObject::invokeMethod(&model, "insertRow", Q_ARG(int, 0), Q_ARG(int, 10));
        QMetaObject::invokeMethod(&model, "insertRow", Q_ARG(int, 1), Q_ARG(int, 20));
        QMetaObject::invokeMethod(&model, "insertRow", Q_ARG(int, 1), Q_ARG(int, 15));
        QCOMPARE(inserted.count(), 3);
        QCOMPARE(inserted.at(2).at(1).toInt(), 1);
        QCOMPARE(inserted.at(2).at(2).toInt(), 1);
        QCOMPARE(model.rowCount(QModelIndex()), 3);
        QCOMPARE(model.property("count").toInt(), 3);
        QCOMPARE(model.data(model.index(1), 0x0100).toInt(), 15);
        QMetaObject::invokeMethod(&model, "moveRow", Q_ARG(int, 0), Q_ARG(int, 2));
        QCOMPARE(moved.count(), 1);
        QCOMPARE(model.data(model.index(0), 0x0100).toInt(), 15);
        QCOMPARE(model.data(model.index(2), 0x0100).toInt(), 10);
        QMetaObject::invokeMethod(&model, "removeRow", Q_ARG(int, 0));
        QCOMPARE(removed.count(), 1);
        QCOMPARE(model.rowCount(QModelIndex()), 2);
        QCOMPARE(model.roleNames().value(0x0100), QByteArray("value"));
    }

    /// Answer 3: yes for the item. A Rust QQuickItem is made by QML, has the flag ItemHasContents, and Qt calls its updatePaintNode on the render thread.
    void aRustQuickItemGetsPaintCalls()
    {
        Araeplay::SpikeSingleton singleton;
        SpikeSingletonForeign::instance = &singleton;
        QQmlEngine engine;
        QQmlComponent component(&engine);
        std::unique_ptr<QObject> root(load(engine, component));
        QVERIFY(root);
        QQuickWindow window;
        window.resize(200, 200);
        auto *rootItem = qobject_cast<QQuickItem *>(root.get());
        QVERIFY(rootItem);
        rootItem->setParentItem(window.contentItem());
        auto *item = qvariant_cast<QQuickItem *>(root->property("item"));
        QVERIFY(item);
        QVERIFY(item->flags().testFlag(QQuickItem::ItemHasContents));
        QCOMPARE(item->property("level").toDouble(), 0.5);
        QCOMPARE(item->width(), 120.0);
        window.show();
        QVERIFY(QTest::qWaitForWindowExposed(&window));
        window.grabWindow();
        QTRY_VERIFY(item->property("paintCount").toInt() > 0);
        root.reset();
        SpikeSingletonForeign::instance = nullptr;
    }

    /// Answer 4: yes with `#[qenum(Object)]`. The enum is in the meta object and QML reads its values.
    void aRustObjectHasAnEnum()
    {
        const QMetaObject &meta = Araeplay::SpikeSingleton::staticMetaObject;
        const int index = meta.indexOfEnumerator("SpikeState");
        QVERIFY(index >= 0);
        const QMetaEnum metaEnum = meta.enumerator(index);
        QCOMPARE(metaEnum.keyCount(), 2);
        QCOMPARE(metaEnum.value(1), 1);
        QCOMPARE(QByteArray(metaEnum.key(1)), QByteArray("Running"));
        

        Araeplay::SpikeSingleton singleton;
        SpikeSingletonForeign::instance = &singleton;
        QQmlEngine engine;
        QQmlComponent component(&engine);
        std::unique_ptr<QObject> root(load(engine, component));
        QVERIFY(root);
        QCOMPARE(root->property("runningValue").toInt(), 1);
        root.reset();
        SpikeSingletonForeign::instance = nullptr;
    }

    /// Answer 6: a type that the engine makes, and a type with only values, both work.
    void aTypeWithNoInstanceWorks()
    {
        Araeplay::SpikeSingleton singleton;
        SpikeSingletonForeign::instance = &singleton;
        QQmlEngine engine;
        QQmlComponent component(&engine);
        std::unique_ptr<QObject> root(load(engine, component));
        QVERIFY(root);
        QCOMPARE(root->property("label").toString(), QStringLiteral("Song 3"));
        QCOMPARE(root->property("hostControl").toInt(), 1);
        root.reset();
        SpikeSingletonForeign::instance = nullptr;
    }

    /// Answer 5: a C++ provider with Rust bytes shows an image in QML.
    void aCoverProviderOfCppGivesRustBytesToAnImage()
    {
        Araeplay::SpikeSingleton singleton;
        SpikeSingletonForeign::instance = &singleton;
        QQmlEngine engine;
        QQmlComponent component(&engine);
        std::unique_ptr<QObject> root(load(engine, component));
        QVERIFY(root);
        constexpr int kReady = 1; // Image.Ready
        QTRY_COMPARE(root->property("coverStatus").toInt(), kReady);
        root.reset();
        SpikeSingletonForeign::instance = nullptr;
    }
};

QTEST_MAIN(TestS1Spike)
#include "tst_s1spike.moc"
