### Fixed

- The Windows thread priority test now waits for the worker to start before checking its
  name and priority, preventing intermittent failures when the worker starts slowly.
