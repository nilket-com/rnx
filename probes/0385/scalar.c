#include <stdio.h>

int main(void) {
    double s = 0.0;
    double x = 0.0;
    for (long i = 0; i < 200000000; ++i) {
        s += x * x + 0.5 * x;
        x += 0.001;
    }
    printf("%.17g\n", s);
    return 0;
}
