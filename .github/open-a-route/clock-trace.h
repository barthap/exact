// Write only to this PressCost launch's Documents folder. A reader may see
// an unfinished event if the process died. Its kind will still be zero.
#include <fcntl.h>
#include <stdatomic.h>
#include <stdint.h>
#include <sys/mman.h>
#include <unistd.h>

enum PressKind { PressLift = 1, PressPush, PressBar, PressModal, PressRuler, PressPulse, PressPause, PressRow };
enum { capacity = 8192 };
typedef struct {
  _Atomic uint32_t kind;
  uint32_t onMain;
  double at, end, cpu, a, b, c, d;
} PressEntry;
typedef struct {
  uint32_t magic, size;
  _Atomic uint32_t count;
  uint32_t route;
  PressEntry events[capacity];
} ClockTrace;
typedef struct {
  double at, cpu;
} PressStamp;
static ClockTrace *clockTrace;

static void startClockTrace(const char *path, const char *tag) {
  int folder = open(path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
  if (folder < 0) return;
  int file = openat(folder, tag, O_RDWR | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0600);
  close(folder);
  if (file < 0) return;
  if (ftruncate(file, sizeof(ClockTrace)) == 0) {
    void *ptr = mmap(NULL, sizeof(ClockTrace), PROT_READ | PROT_WRITE, MAP_SHARED, file, 0);
    if (ptr != MAP_FAILED) {
      clockTrace = ptr;
      clockTrace->magic = 0x31504d54;
      clockTrace->size = sizeof(PressEntry);
      clockTrace->route = tag[0] - '0';
      atomic_init(&clockTrace->count, 0);
    }
  }
  close(file);
}

static PressStamp sampleTime(void) {
  struct timespec now;
  if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &now) != 0) return (PressStamp){CACurrentMediaTime(), -1};
  return (PressStamp){CACurrentMediaTime(), now.tv_sec + now.tv_nsec / 1e9};
}

static void recordStamp(enum PressKind kind, double at, double end, double cpu, double a, double b, double c, double d) {
  uint32_t i = atomic_fetch_add_explicit(&clockTrace->count, 1, memory_order_relaxed);
  if (i >= capacity) return;
  PressEntry *e = &clockTrace->events[i];
  e->at = at;
  e->end = end;
  e->cpu = cpu;
  e->onMain = pthread_main_np() != 0;
  e->a = a;
  e->b = b;
  e->c = c;
  e->d = d;
  atomic_store_explicit(&e->kind, kind, memory_order_release);
}


static void writeSpan(enum PressKind kind, PressStamp start, double a, double b, double c, double d) {
  PressStamp end = sampleTime();
  double cpu = start.cpu < 0 || end.cpu < 0 ? -1 : end.cpu - start.cpu;
  recordStamp(kind, start.at, end.at, cpu, a, b, c, d);
}

// Called by the timed build. The two wall times bracket the absolute
// thread CPU reading, including any time we spent off CPU.
void mark_exact_rows(int32_t tag, uint64_t revision, intptr_t count, double seconds) {
  if (!clockTrace) return;
  double at = CACurrentMediaTime();
  PressStamp end = sampleTime();
  recordStamp(PressRow, at, end.at, end.cpu, tag, revision, count, seconds);
}
