// Explicit saves and automatic Office updates share the same ordering per tab.
// A failed write must be visible to its caller without blocking a later retry.
const pending = new WeakMap();

export async function withOfficeWrite(tab, write) {
  if (!tab) return write();
  const previous = pending.get(tab);
  const task = previous ? previous.then(write, write) : Promise.resolve().then(write);
  pending.set(tab, task);
  try {
    return await task;
  } finally {
    if (pending.get(tab) === task) pending.delete(tab);
  }
}
