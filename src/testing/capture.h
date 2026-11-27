// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "testing/apierror.h"

#include <functional>
#include <optional>

namespace Flutterplay::Testing
{
/// Keep the result that an asynchronous API call gives to its callback.
/// Wait for it with QTRY_VERIFY(capture.done()).
template<typename T>
class Capture
{
public:
    std::function<void(ApiResult<T>)> callback()
    {
        return [this](ApiResult<T> result) {
            m_result.emplace(std::move(result));
        };
    }

    bool done() const
    {
        return m_result.has_value();
    }

    const ApiResult<T> &result() const
    {
        return *m_result;
    }

    void reset()
    {
        m_result.reset();
    }

private:
    std::optional<ApiResult<T>> m_result;
};
} // namespace Flutterplay::Testing
