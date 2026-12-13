// Private to the installed x86-64 GNU/Linux image and its CLI. Rust's
// available_parallelism still handles cgroups, CPU counting and fallback.
// Use the existing syscall import so programs that never discover their
// CPU set don't pay for resolving another libc symbol at process startup.
#define _GNU_SOURCE
#include <limits.h>
#include <sched.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

__attribute__((visibility("hidden")))
int sched_getaffinity(pid_t pid, size_t size, cpu_set_t *mask) {
	// Match the GNU wrapper. Linux returns bytes written on success,
	// whereas libc clears the unused tail and returns zero.
	size_t limit = size < INT_MAX ? size : INT_MAX;
	long written = syscall(SYS_sched_getaffinity, pid, limit, mask);
	if (written < 0) return -1;
	memset((unsigned char *)mask + written, 0, size - (size_t)written);
	return 0;
}
