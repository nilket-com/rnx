#define _POSIX_C_SOURCE 200809L
#include <stdbool.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static uint64_t nanos(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) exit(1);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

int main(int argc, char **argv) {
#ifdef BOOL_PATTERNS
    if (argc != 4 || argv[3][0] < '0' || argv[3][0] > '5' || argv[3][1]) return 2;
    const char pattern = argv[3][0];
#else
    if (argc != 3) return 2;
#endif
    size_t n = strtoul(argv[1], NULL, 10);
    size_t passes = strtoul(argv[2], NULL, 10);
#if KIND == 1
    typedef int64_t element;
#elif KIND == 2
    typedef double element;
#elif KIND == 3
    typedef bool element;
#else
#error "unknown kind"
#endif
    element *values = calloc(n, sizeof *values);
    if (!values) return 1;
#ifdef DOT
    element *right = calloc(n, sizeof *right);
    if (!right) return 1;
#endif
    for (size_t i = 0; i < n; ++i) {
#if KIND == 1
        values[i] = (int64_t)(i % 31) - 12;
#ifdef DOT
        right[i] = (int64_t)(i % 17) - 4;
#endif
#elif KIND == 2
        values[i] = (double)(i % 31) * 0.1 + 0.125;
#ifdef DOT
        right[i] = (double)(i % 17) * 0.125 - 0.5;
#endif
#else
#ifdef BOOL_PATTERNS
        switch (pattern) {
        case '0': values[i] = i % 3 == 0; break;
        case '1': values[i] = true; break;
        case '2': values[i] = false; break;
        case '3': values[i] = i % 2 == 0; break;
        case '4': values[i] = i == 0; break;
        case '5': values[i] = i + 1 == n; break;
        }
#else
        values[i] = i % 3 == 0;
#endif
#endif
    }
#if KIND == 2
    double sum = 0.0;
#else
    int64_t sum = 0;
#endif
    __asm__ volatile("" : : "r"(values) : "memory");
    uint64_t start = nanos();
    for (size_t p = 0; p < passes; ++p) {
#ifdef DOT
        __asm__ volatile("" : : "r"(values), "r"(right) : "memory");
        for (size_t j = 0; j < n; ++j) sum += values[j] * right[j];
#elif defined(NEGATED_SUM)
        __asm__ volatile("" : : "r"(values) : "memory");
        for (size_t j = 0; j < n; ++j) sum += -values[j];
#else
        __asm__ volatile("" : : "r"(values) : "memory");
        for (size_t j = 0; j < n; ++j) sum += values[j];
#endif
    }
    __asm__ volatile("" : "+m"(sum) : : "memory");
    uint64_t elapsed = nanos() - start;
#if KIND == 2
    printf("%.17g\n", sum);
#else
    printf("%" PRId64 "\n", sum);
#endif
    fprintf(stderr, "%" PRIu64 "\n", elapsed);
#ifdef DOT
    free(right);
#endif
    free(values);
    return 0;
}
