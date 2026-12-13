#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <sched.h>
#include <string.h>

extern int image_affinity(pid_t, size_t, cpu_set_t *);

static void compare(pid_t pid, size_t bytes) {
	cpu_set_t reference[2], image[2];
	memset(reference, 0xa5, sizeof reference);
	memset(image, 0xa5, sizeof image);
	errno = 0;
	int expected = sched_getaffinity(pid, bytes, reference);
	int error = errno;
	errno = 0;
	int actual = image_affinity(pid, bytes, image);
	assert(actual == expected && errno == error);
	assert(!memcmp(reference, image, sizeof image));
}

int main(void) {
	compare(0, sizeof(cpu_set_t));
	compare(0, 2 * sizeof(cpu_set_t));
	compare(0, 1);
	compare(-1, sizeof(cpu_set_t));
}
