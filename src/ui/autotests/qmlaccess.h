// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Typed wrappers for the tests of the user interface. A test reaches a glue object through the accessors of UiFixture, which return QObject *.
// A test uses only what QML sees: the properties, the invokable methods, and the signals. The wrappers read a property, set a property,
// call a method, and wait for a value. A failure of a wrapper is a failure of the test.
//
// The C++ only things that QML cannot reach are NOT here. A test keeps them in a helper that has "CppOnly" in its name.

#include <QMetaMethod>
#include <QMetaObject>
#include <QObject>
#include <QTest>
#include <QVariant>

#include <type_traits>

namespace Araeplay::Testing
{
/// Read the property "name" of "object" as a "T". A missing property fails the test and gives a default value.
template<typename T>
T prop(const QObject *object, const char *name)
{
    if (!object) {
        QTest::qFail(qPrintable(QStringLiteral("The object for the property \"%1\" is null").arg(QLatin1String(name))), __FILE__, __LINE__);
        return T();
    }
    const QVariant value = object->property(name);
    if (!value.isValid()) {
        QTest::qFail(qPrintable(QStringLiteral("The object %1 has no property \"%2\"").arg(QLatin1String(object->metaObject()->className()), QLatin1String(name))),
                     __FILE__,
                     __LINE__);
        return T();
    }
    return value.value<T>();
}

/// Read the property "name" of "object" as a "T", or give "fallback" when the property is missing. The test does not fail.
template<typename T>
T propOr(const QObject *object, const char *name, const T &fallback)
{
    const QVariant value = object ? object->property(name) : QVariant();
    return value.isValid() ? value.value<T>() : fallback;
}

/// The object in the property "name" of "object". It is how QML reaches the parts of a glue object, for example "controller" of the playback object.
inline QObject *child(const QObject *object, const char *name)
{
    return prop<QObject *>(object, name);
}

/// Set the property "name" of "object". It fails the test when the property does not exist or is read only.
inline void setProp(QObject *object, const char *name, const QVariant &value)
{
    if (!object || !object->setProperty(name, value)) {
        QTest::qFail(qPrintable(QStringLiteral("The property \"%1\" cannot be set").arg(QLatin1String(name))), __FILE__, __LINE__);
    }
}

/// An enum argument or result with the name of its type as the method declares it, for example EnumArg{"Kind", Kind::Album}. A method matches the
/// name of the declared type, which is the bare name of the enum, and not the name with the class in front.
template<typename E>
struct EnumArg
{
    const char *typeName;
    E value;
};
template<typename E>
EnumArg(const char *, E) -> EnumArg<E>;

namespace detail
{
template<typename T>
QArgument<T> makeArgument(const T &value)
{
    return QArgument<T>(QMetaType::fromType<T>().name(), value);
}
template<typename E>
QArgument<E> makeArgument(const EnumArg<E> &argument)
{
    return QArgument<E>(argument.typeName, argument.value);
}
} // namespace detail

/// Call the invokable method "method" of "object" with the arguments. The type of an argument must be the type of the parameter,
/// for example QString, int, bool, QVariant, or QVariantMap. The call returns false and fails the test when the method does not exist.
template<typename... Args>
bool invoke(QObject *object, const char *method, const Args &...args)
{
    const bool ok = object
        && QMetaObject::invokeMethod(object, method, Qt::DirectConnection, detail::makeArgument(args)...);
    if (!ok) {
        QTest::qFail(qPrintable(QStringLiteral("The method \"%1\" cannot be called").arg(QLatin1String(method))), __FILE__, __LINE__);
    }
    return ok;
}

/// Call the invokable method "method" of "object" and give its result as an "R".
template<typename R, typename... Args>
R invokeR(QObject *object, const char *method, const Args &...args)
{
    R result{};
    const bool ok = object
        && QMetaObject::invokeMethod(object,
                                     method,
                                     Qt::DirectConnection,
                                     QReturnArgument<R>(QMetaType::fromType<R>().name(), result),
                                     detail::makeArgument(args)...);
    if (!ok) {
        QTest::qFail(qPrintable(QStringLiteral("The method \"%1\" cannot be called").arg(QLatin1String(method))), __FILE__, __LINE__);
    }
    return result;
}

/// Call the invokable method "method" of "object" and give its enum result as an "E". "typeName" is the declared name of the enum type.
template<typename E, typename... Args>
E invokeEnum(QObject *object, const char *method, const char *typeName, const Args &...args)
{
    E result{};
    const bool ok = object
        && QMetaObject::invokeMethod(object, method, Qt::DirectConnection, QReturnArgument<E>(typeName, result), detail::makeArgument(args)...);
    if (!ok) {
        QTest::qFail(qPrintable(QStringLiteral("The method \"%1\" cannot be called").arg(QLatin1String(method))), __FILE__, __LINE__);
    }
    return result;
}

/// Wait until the property "name" of "object" is "expected". It gives false after the time in "timeoutMs".
inline bool waitForProp(const QObject *object, const char *name, const QVariant &expected, int timeoutMs = 5'000)
{
    return QTest::qWaitFor(
        [object, name, &expected]() {
            return object->property(name) == expected;
        },
        timeoutMs);
}
} // namespace Araeplay::Testing
