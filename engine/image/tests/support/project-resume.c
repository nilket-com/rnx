// Make an otherwise valid retained resume for a generated test application.
#define _GNU_SOURCE
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

int main(int argc, char **argv) {
	if (argc != 2) return 2;
	struct stat target;
	if (stat(argv[1], &target) != 0) return 2;
	int fd = memfd_create("rnx-test-project-file", MFD_ALLOW_SEALING);
	if (fd < 3) return 2;
	const char *source = "pub fn main(_) { println!(\"sealed-resume-entry\"); 0 }";
	char marker[64];
	snprintf(marker, sizeof(marker), "--rnx-resume-project-file-v1=%d", fd);
	const int limit = 8 * 1024 * 1024;
	int remaining = limit - (int)strlen(source);
	int wrote = dprintf(fd,
		"{\"version\":1,\"pid\":%ld,\"device\":%ju,\"inode\":%ju,"
		"\"argv\":[\"run\",\"--budget\",\"1000000\",\"main.rn\"],\"budget\":1000000,"
		"\"route\":{\"route\":\"legacy_refusal\"},\"unblock\":false,\"title\":false,"
		"\"sources\":{\"texts\":[[[109,97,105,110,46,114,110],"
		"\"pub fn main(_) { println!(\\\"sealed-resume-entry\\\"); 0 }\"]],"
		"\"lookups\":[],\"mounts\":[],\"limit\":%d,\"remaining\":%d,\"exhausted\":false}}",
		(long)getpid(), (uintmax_t)target.st_dev, (uintmax_t)target.st_ino, limit, remaining);
	if (wrote < 0 || lseek(fd, 0, SEEK_SET) != 0 ||
	    fcntl(fd, F_ADD_SEALS, F_SEAL_WRITE | F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL) < 0)
		return 2;
	execl(argv[1], argv[1], marker, "run", "--budget", "1000000", "main.rn", (char *)NULL);
	return 2;
}
