#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint64_t nanos(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts)) exit(1);
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

/* The barrier keeps each pass observable. Only this function disables SIMD. */
__attribute__((noinline, noclone, optimize("no-tree-vectorize")))
static int64_t count(const uint8_t *bits, size_t n, size_t passes) {
    int64_t total = 0;
    for (size_t pass = 0; pass < passes; ++pass) {
        __asm__ volatile("" : : "r"(bits) : "memory");
        for (size_t j = 0; j < n; ++j)
            total += (bits[j >> 3] >> (j & 7)) & 1;
    }
    return total;
}

int main(int argc, char **argv) {
    if (argc != 3 && argc != 4) return 2;
    size_t n = strtoul(argv[1], NULL, 10);
    size_t passes = strtoul(argv[2], NULL, 10);
    int pattern = argc == 4 ? atoi(argv[3]) : 0;
    uint8_t *bits = calloc(n / 8 + (n % 8 != 0) + (n == 0), 1);
    if (!bits) return 1;
    for (size_t i = 0; i < n; ++i) {
        int value;
        switch (pattern) {
        case 0: value = i % 3 == 0; break;
        case 1: value = 1; break;
        case 2: value = 0; break;
        case 3: value = i % 2 == 0; break;
        case 4: value = i == 0; break;
        case 5: value = i == n - 1; break;
        default: return 2;
        }
        bits[i / 8] |= (uint8_t)(value << (i % 8));
    }
    uint64_t start = nanos();
    int64_t total = count(bits, n, passes);
    __asm__ volatile("" : "+m"(total) : : "memory");
    uint64_t elapsed = nanos() - start;
    printf("%" PRId64 "\n", total);
    fprintf(stderr, "%" PRIu64 "\n", elapsed);
    free(bits);
    return 0;
}
