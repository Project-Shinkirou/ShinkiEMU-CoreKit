# Session resource cache

`ResourceCache<K, V>` is an in-memory LRU with entry and byte limits. It stores neither paths nor persistent data. Use a separate instance per source or include the source revision in the key. A hit refreshes recency. Inserting a replacement removes the old value even if the replacement exceeds the budget.

Charge the retained payload size at insertion. The budget excludes allocator overhead and values held beyond eviction by external owners. Store immutable buffers in `Arc` when in-flight tasks can outlive the cache entry. Parse and validate archive members before insertion.
