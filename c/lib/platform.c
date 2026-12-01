/* SPDX-License-Identifier: MIT */
#define CAML_INTERNALS

#include "platform.h"
#include <stdlib.h>
#include <errno.h>
#if defined(_WIN32)
#include <malloc.h>
#endif

pool * bxr_alloc_uninitialised_pool(size_t size)
{
  void *p = NULL;
#if defined(_WIN32)
  /* ocaml-interop fork: MinGW has no posix_memalign. Memory from
     _aligned_malloc must be released with _aligned_free (below). */
  p = _aligned_malloc(size, size);
  if (p == NULL) return NULL;
#else
  int err = posix_memalign(&p, size, size);
  assert(err != EINVAL);
  if (err == ENOMEM) return NULL;
#endif
  assert(p != NULL);
  return p;
}

void bxr_free_pool(pool *p) {
#if defined(_WIN32)
    _aligned_free(p);
#else
    free(p);
#endif
}

bool bxr_initialize_mutex(pthread_mutex_t *mutex)
{
  return 0 == pthread_mutex_init(mutex, NULL);
}

void bxr_mutex_lock(pthread_mutex_t *mutex)
{
  pthread_mutex_lock(mutex);
}

void bxr_mutex_unlock(pthread_mutex_t *mutex)
{
  pthread_mutex_unlock(mutex);
}
