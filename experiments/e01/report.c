#include <inttypes.h>
#include <stdio.h>
int32_t e01_report(int64_t value) {
    if (value != 42) return 42;
    if (printf("Hello, World!\n%" PRId64 "\n", value) < 0) return 70;
    return fflush(stdout) == 0 ? 0 : 70;
}
