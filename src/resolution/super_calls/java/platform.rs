/// Public and protected member types, including inherited ones, through Java 21.
pub(super) fn excludes_member(path: &str, name: &str) -> bool {
    let members: &[&str] = match path {
        "java.util.Map"
        | "java.util.SortedMap"
        | "java.util.NavigableMap"
        | "java.util.concurrent.ConcurrentMap" => &["Entry"],
        "java.util.AbstractMap" => &["Entry", "SimpleEntry", "SimpleImmutableEntry"],
        "java.lang.Thread" => &["Builder", "State", "UncaughtExceptionHandler"],
        "java.lang.Enum" => &["EnumDesc"],
        "java.util.concurrent.Future" => &["State"],
        "java.util.Spliterator"
        | "java.util.Spliterator.OfPrimitive"
        | "java.util.Spliterator.OfInt"
        | "java.util.Spliterator.OfLong"
        | "java.util.Spliterator.OfDouble" => &["OfPrimitive", "OfInt", "OfLong", "OfDouble"],
        "java.util.concurrent.locks.AbstractQueuedSynchronizer" => &["ConditionObject"],
        "java.util.concurrent.locks.ReentrantReadWriteLock" => &["ReadLock", "WriteLock"],
        "java.io.Closeable"
        | "java.io.FilterInputStream"
        | "java.io.FilterOutputStream"
        | "java.io.InputStream"
        | "java.io.OutputStream"
        | "java.io.Serializable"
        | "java.lang.AutoCloseable"
        | "java.lang.CharSequence"
        | "java.lang.Cloneable"
        | "java.lang.Comparable"
        | "java.lang.Error"
        | "java.lang.Exception"
        | "java.lang.Iterable"
        | "java.lang.Number"
        | "java.lang.Record"
        | "java.lang.Runnable"
        | "java.lang.RuntimeException"
        | "java.lang.Throwable"
        | "java.lang.reflect.InvocationHandler"
        | "java.util.AbstractCollection"
        | "java.util.AbstractList"
        | "java.util.AbstractQueue"
        | "java.util.AbstractSequentialList"
        | "java.util.AbstractSet"
        | "java.util.ArrayList"
        | "java.util.Collection"
        | "java.util.Comparator"
        | "java.util.Deque"
        | "java.util.Iterator"
        | "java.util.List"
        | "java.util.ListIterator"
        | "java.util.Map.Entry"
        | "java.util.NavigableSet"
        | "java.util.Queue"
        | "java.util.RandomAccess"
        | "java.util.Set"
        | "java.util.SortedSet"
        | "java.util.concurrent.AbstractExecutorService"
        | "java.util.concurrent.BlockingQueue"
        | "java.util.concurrent.Callable"
        | "java.util.concurrent.Executor"
        | "java.util.concurrent.ExecutorService"
        | "java.util.concurrent.ScheduledExecutorService"
        | "java.util.concurrent.locks.ReentrantLock" => &[],
        _ => return false,
    };
    !members.contains(&name)
}
