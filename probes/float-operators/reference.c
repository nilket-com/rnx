#define _POSIX_C_SOURCE 200809L
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint64_t nanos(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) exit(1);
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

int main(int argc, char **argv) {
    double result;
    uint64_t count, start, end;
    if (argc == 5 && strcmp(argv[1], "deviation") == 0) {
        size_t length = strtoul(argv[2], NULL, 10);
        size_t passes = strtoul(argv[3], NULL, 10);
        double centre = strtod(argv[4], NULL);
        double *values = calloc(length, sizeof *values);
        if (!values) return 1;
        for (size_t i = 0; i < length; ++i)
            values[i] = (double)(i % 31) * 0.1 + 0.125;
        result = 0.0;
        count = passes * length;
        __asm__ volatile("" : : "r"(values) : "memory");
        start = nanos();
        for (size_t p = 0; p < passes; ++p) {
            __asm__ volatile("" : : "r"(values) : "memory");
            for (size_t j = 0; j < length; ++j) {
                double difference = values[j] - centre;
                result += difference * difference;
            }
        }
        __asm__ volatile("" : "+m"(result) : : "memory");
        end = nanos();
        free(values);
    } else if (argc == 4 && strcmp(argv[1], "decay") == 0) {
        double stop = strtod(argv[2], NULL), divisor = strtod(argv[3], NULL);
        result = 1.0;
        count = 0;
        start = nanos();
        while (result > stop) {
            result /= divisor;
            ++count;
        }
        __asm__ volatile("" : "+m"(result), "+m"(count) : : "memory");
        end = nanos();
    } else {
        return 2;
    }
    printf("%" PRIu64 " %.17g\n", count, result);
    fprintf(stderr, "%" PRIu64 "\n", end - start);
    return 0;
}
