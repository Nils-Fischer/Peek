// ring_buffer.hpp: fixed-capacity FIFO buffer, header-only.
#pragma once

#include <array>
#include <cstddef>
#include <optional>
#include <stdexcept>
#include <utility>

namespace util {

template <typename T, std::size_t N>
class RingBuffer {
    static_assert(N > 0, "capacity must be positive");

public:
    using value_type = T;
    using size_type = std::size_t;

    [[nodiscard]] constexpr size_type capacity() const noexcept { return N; }
    [[nodiscard]] size_type size() const noexcept { return count_; }
    [[nodiscard]] bool empty() const noexcept { return count_ == 0; }
    [[nodiscard]] bool full() const noexcept { return count_ == N; }

    /// Adds `value`; when full, overwrites the oldest element.
    template <typename U>
    void push(U&& value) {
        data_[(head_ + count_) % N] = std::forward<U>(value);
        if (full()) {
            head_ = (head_ + 1) % N;
        } else {
            ++count_;
        }
    }

    std::optional<T> pop() {
        if (empty()) return std::nullopt;
        T out = std::move(data_[head_]);
        head_ = (head_ + 1) % N;
        --count_;
        return out;
    }

    const T& operator[](size_type i) const {
        if (i >= count_) throw std::out_of_range("RingBuffer index");
        return data_[(head_ + i) % N];
    }

private:
    std::array<T, N> data_{};
    size_type head_ = 0;
    size_type count_ = 0;
};

}  // namespace util

template <typename T>
concept TrivialItem = std::is_trivially_copyable_v<T>;
