#include <sidereon.h>

#include <cstring>
#include <stdexcept>
#include <thread>

static bool refused(int month, int day) {
    double value = 1;
    return sidereon_day_of_year(2026, month, day, 0, 0, 0, &value) ==
               SIDEREON_STATUS_INVALID_ARGUMENT && value == 0;
}

static bool last_error_is(const char *expected) {
    char text[128];
    return sidereon_last_error_message(text, sizeof text) == std::strlen(expected) &&
           std::strcmp(text, expected) == 0;
}

static void raise_error() {
    throw std::runtime_error("consumer");
}

static void call(void (*fn)(), bool &unwound) {
    struct Guard {
        bool &flag;
        ~Guard() { flag = true; }
    } guard{unwound};
    fn();
}

int main() {
    if (!refused(-1, 1)) return 1;
    bool ok = false;
    std::thread other([&] {
        ok = last_error_is("") && refused(1, -1) &&
             last_error_is("sidereon_day_of_year: day is outside uint8 range");
    });
    other.join();
    if (!ok || !last_error_is("sidereon_day_of_year: month is outside uint8 range")) return 2;

    bool unwound = false;
    // Keep the intervening frame even in an optimized consumer.
    auto volatile invoke = &call;
    try {
        invoke(raise_error, unwound);
    } catch (const std::runtime_error &error) {
        return unwound && std::strcmp(error.what(), "consumer") == 0 ? 0 : 3;
    }
    return 4;
}
