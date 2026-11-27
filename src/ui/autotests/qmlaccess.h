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

#include <array>
#include <type_traits>
#include <utility>

namespace Flutterplay::Testing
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
/// True when an argument can go to a parameter of the metatype "param". An enum argument matches the declared name of its type.
template<typename T>
bool argumentMatches(const QMetaType &param, const T &)
{
    return param == QMetaType::fromType<T>();
}
template<typename E>
bool argumentMatches(const QMetaType &param, const EnumArg<E> &argument)
{
    const QByteArray name = param.name();
    const QByteArray declared(argument.typeName);
    QByteArray scoped("::");
    scoped.append(declared);
    return name == declared || name.endsWith(scoped);
}

template<typename... Args, std::size_t... I>
bool allArgumentsMatch(const QMetaMethod &method, std::index_sequence<I...>, const Args &...args)
{
    return (argumentMatches(method.parameterMetaType(static_cast<int>(I)), args) && ...);
}

/// The invokable method of "object" that QML calls for "name": the same name, the same count of arguments, and the same metatype of every argument.
/// QML compares metatypes, not type names, so QVariantMap and QMap<QString,QVariant> are one type. The returned method is invalid when none matches.
template<typename... Args>
QMetaMethod findMethod(const QObject *object, const char *name, const Args &...args)
{
    if (!object) {
        return {};
    }
    const QMetaObject *meta = object->metaObject();
    for (int i = 0; i < meta->methodCount(); ++i) {
        const QMetaMethod method = meta->method(i);
        if (method.methodType() == QMetaMethod::Signal || method.name() != name || method.parameterCount() != static_cast<int>(sizeof...(Args))) {
            continue;
        }
        if (allArgumentsMatch(method, std::index_sequence_for<Args...>{}, args...)) {
            return method;
        }
    }
    return {};
}

template<typename T>
QArgument<T> namedArgument(const QByteArray &name, const T &value)
{
    return QArgument<T>(name.constData(), value);
}
template<typename E>
QArgument<E> namedArgument(const QByteArray &name, const EnumArg<E> &argument)
{
    return QArgument<E>(name.constData(), argument.value);
}

/// Call the method "found". The arguments and the result carry the type names that the method declares, so that the name lookup of QMetaObject
/// and its check of the result find it. "result" is null for a call without a result.
template<typename... Args, std::size_t... I>
bool callFound(QObject *object, const QMetaMethod &found, void *result, std::index_sequence<I...>, const Args &...args)
{
    const std::array<QByteArray, sizeof...(Args)> names{found.parameterTypeName(static_cast<int>(I))...};
    const QByteArray resultName = found.typeName();
    const QGenericReturnArgument returnArgument = result ? QGenericReturnArgument(resultName.constData(), result) : QGenericReturnArgument();
    return QMetaObject::invokeMethod(object, found.name().constData(), Qt::DirectConnection, returnArgument, namedArgument(names[I], args)...);
}

/// Find and call the method "method" of "object". It fails the test when no method matches.
template<typename... Args>
bool callByName(QObject *object, const char *method, void *result, const Args &...args)
{
    const QMetaMethod found = findMethod(object, method, args...);
    const bool ok = found.isValid() && callFound(object, found, result, std::index_sequence_for<Args...>{}, args...);
    if (!ok) {
        QTest::qFail(qPrintable(QStringLiteral("The method \"%1\" cannot be called").arg(QLatin1String(method))), __FILE__, __LINE__);
    }
    return ok;
}
} // namespace detail

/// Call the invokable method "method" of "object" with the arguments. The type of an argument must be the type of the parameter,
/// for example QString, int, bool, QVariant, or QVariantMap. The call returns false and fails the test when the method does not exist.
template<typename... Args>
bool invoke(QObject *object, const char *method, const Args &...args)
{
    return detail::callByName(object, method, nullptr, args...);
}

/// Call the invokable method "method" of "object" and give its result as an "R".
template<typename R, typename... Args>
R invokeR(QObject *object, const char *method, const Args &...args)
{
    R result{};
    detail::callByName(object, method, &result, args...);
    return result;
}

/// Call the invokable method "method" of "object" and give its enum result as an "E".
template<typename E, typename... Args>
E invokeEnum(QObject *object, const char *method, const Args &...args)
{
    E result{};
    detail::callByName(object, method, &result, args...);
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
} // namespace Flutterplay::Testing
