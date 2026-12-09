use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `android.os.Looper` minimal: identitas main looper tanpa antrean nyata.
    pub(crate) fn looper_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getMainLooper", "()Landroid/os/Looper;") | ("myLooper", "()Landroid/os/Looper;") => {
                Some(Ok(Self::new_looper(heap)))
            }
            ("prepare", "()V") | ("prepareMainLooper", "()V") => Some(Ok(Value::Int(0))),
            ("loop", "()V") => Some(Err(arunika_dex_engine::MAIN_LOOP_IDLE.to_string())),
            ("quit", "()V") | ("quitSafely", "()V") => Some(Ok(Value::Int(0))),
            ("isCurrentThread", "()Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }

    /// `android.os.Handler`: `post` mencatat Runnable untuk dijalankan engine
    /// sekali setelah lifecycle.
    pub(crate) fn handler_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V")
            | ("<init>", "(Landroid/os/Looper;)V")
            | ("<init>", "(Landroid/os/Looper;Landroid/os/Handler$Callback;)V")
            | ("<init>", "(Landroid/os/Handler$Callback;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::reset_queue(heap, "Landroid/os/Handler;", reference)?;
                Ok(Value::Int(0))
            })()),
            ("post", "(Ljava/lang/Runnable;)Z")
            | ("postDelayed", "(Ljava/lang/Runnable;J)Z")
            | ("postAtFrontOfQueue", "(Ljava/lang/Runnable;)Z")
            | ("postAtTime", "(Ljava/lang/Runnable;J)Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let runnable = args.get(1).copied().ok_or("post butuh Runnable")?;
                Self::push_to_queue(heap, "Landroid/os/Handler;", reference, runnable)?;
                Ok(Value::Int(1))
            })()),
            ("removeCallbacks", "(Ljava/lang/Runnable;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let runnable = args.get(1).copied().unwrap_or(Value::Int(0));
                Self::remove_from_queue(heap, "Landroid/os/Handler;", reference, runnable)?;
                Ok(Value::Int(0))
            })()),
            ("removeCallbacksAndMessages", "(Ljava/lang/Object;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::clear_queue(heap, "Landroid/os/Handler;", reference)?;
                Ok(Value::Int(0))
            })()),
            ("getLooper", "()Landroid/os/Looper;") => Some(Ok(Self::new_looper(heap))),
            ("hasMessages", "(I)Z") | ("hasCallbacks", "(Ljava/lang/Runnable;)Z") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    /// `android.os.HandlerThread`: thread latar belakang dengan Looper.
    pub(crate) fn handler_thread_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "<init>" | "start" | "quit" | "quitSafely" | "getLooper" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.os.Message`: objek pesan untuk Handler.
    pub(crate) fn message_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "<init>" | "obtain" | "recycle" | "sendToTarget" | "getWhen" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.os.AsyncTask`: tugas latar belakang.
    pub(crate) fn async_task_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "<init>" | "execute" | "executeOnExecutor" | "cancel" | "getStatus"
            | "onPreExecute" | "doInBackground" | "onPostExecute" | "onProgressUpdate"
            | "onCancelled" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// Siapkan antrean kosong pada field 1 milik instance `owner`.
    pub(crate) fn reset_queue(heap: &mut Heap, owner: &str, reference: u32) -> Result<(), String> {
        let list = heap.alloc(Object::List {
            type_name: "Ljava/util/ArrayList;".to_owned(),
            elements: Vec::new(),
        });
        match heap.get_mut(reference) {
            Some(Object::Instance { type_name, fields }) if type_name == owner => {
                fields.insert(0, Value::Int(0));
                fields.insert(1, list);
                Ok(())
            }
            _ => Err(format!("objek bukan {owner}")),
        }
    }

    pub(crate) fn push_to_queue(
        heap: &mut Heap,
        owner: &str,
        reference: u32,
        task: Value,
    ) -> Result<(), String> {
        let list = match heap.get(reference) {
            Some(Object::Instance { type_name, fields }) if type_name == owner => {
                fields.get(&1).and_then(|value| value.as_ref())
            }
            _ => return Err(format!("objek bukan {owner}")),
        };
        match list.and_then(|index| heap.get_mut(index)) {
            Some(Object::List { elements, .. }) => {
                elements.push(task);
                Ok(())
            }
            _ => Err("antrean tugas tidak tersedia".to_string()),
        }
    }

    pub(crate) fn remove_from_queue(
        heap: &mut Heap,
        owner: &str,
        reference: u32,
        task: Value,
    ) -> Result<(), String> {
        let list = match heap.get(reference) {
            Some(Object::Instance { type_name, fields }) if type_name == owner => {
                fields.get(&1).and_then(|value| value.as_ref())
            }
            _ => return Err(format!("objek bukan {owner}")),
        };
        match list.and_then(|index| heap.get_mut(index)) {
            Some(Object::List { elements, .. }) => {
                elements.retain(|candidate| *candidate != task);
                Ok(())
            }
            _ => Err("antrean tugas tidak tersedia".to_string()),
        }
    }

    pub(crate) fn clear_queue(heap: &mut Heap, owner: &str, reference: u32) -> Result<(), String> {
        let list = match heap.get(reference) {
            Some(Object::Instance { type_name, fields }) if type_name == owner => {
                fields.get(&1).and_then(|value| value.as_ref())
            }
            _ => return Err(format!("objek bukan {owner}")),
        };
        match list.and_then(|index| heap.get_mut(index)) {
            Some(Object::List { elements, .. }) => {
                elements.clear();
                Ok(())
            }
            _ => Err("antrean tugas tidak tersedia".to_string()),
        }
    }

    /// Executor kooperatif.
    pub(crate) fn executors_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("newFixedThreadPool", "(I)Ljava/util/concurrent/ExecutorService;")
            | ("newSingleThreadExecutor", "()Ljava/util/concurrent/ExecutorService;")
            | ("newCachedThreadPool", "()Ljava/util/concurrent/ExecutorService;")
            | ("newWorkStealingPool", "()Ljava/util/concurrent/ExecutorService;")
            | ("newWorkStealingPool", "(I)Ljava/util/concurrent/ExecutorService;")
            | ("newScheduledThreadPool", "(I)Ljava/util/concurrent/ScheduledExecutorService;")
            | (
                "newSingleThreadScheduledExecutor",
                "()Ljava/util/concurrent/ScheduledExecutorService;",
            ) => Some(Ok(Self::new_executor(heap))),
            _ => None,
        }
    }

    /// `ExecutorService`: `execute`/`submit`/`schedule` mencatat tugas.
    pub(crate) fn executor_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        const OWNER: &str = "Ljava/util/concurrent/ExecutorService;";
        match (method, signature) {
            ("execute", "(Ljava/lang/Runnable;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let task = args.get(1).copied().ok_or("execute butuh Runnable")?;
                Self::push_to_queue(heap, OWNER, reference, task)?;
                Ok(Value::Int(0))
            })()),
            ("submit", "(Ljava/lang/Runnable;)Ljava/util/concurrent/Future;")
            | ("submit", "(Ljava/lang/Runnable;Ljava/lang/Object;)Ljava/util/concurrent/Future;")
            | ("submit", "(Ljava/util/concurrent/Callable;)Ljava/util/concurrent/Future;") => {
                Some((|| {
                    let reference = Self::this_ref(args)?;
                    let task = args.get(1).copied().ok_or("submit butuh tugas")?;
                    Self::push_to_queue(heap, OWNER, reference, task)?;
                    Ok(Self::new_future(heap))
                })())
            }
            (
                "schedule",
                "(Ljava/lang/Runnable;JLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
            )
            | (
                "schedule",
                "(Ljava/util/concurrent/Callable;JLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
            )
            | (
                "scheduleAtFixedRate",
                "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
            )
            | (
                "scheduleWithFixedDelay",
                "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
            ) => Some((|| {
                let reference = Self::this_ref(args)?;
                let task = args.get(1).copied().ok_or("schedule butuh tugas")?;
                Self::push_to_queue(heap, OWNER, reference, task)?;
                Ok(Self::new_future(heap))
            })()),
            ("shutdown", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::mark_shutdown(heap, OWNER, reference)?;
                Ok(Value::Int(0))
            })()),
            ("shutdownNow", "()Ljava/util/List;") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::mark_shutdown(heap, OWNER, reference)?;
                Self::clear_queue(heap, OWNER, reference)?;
                Ok(heap.alloc(Object::List {
                    type_name: "Ljava/util/ArrayList;".to_owned(),
                    elements: Vec::new(),
                }))
            })()),
            ("isShutdown", "()Z") | ("isTerminated", "()Z") => Some((|| {
                let reference = Self::this_ref(args)?;
                let flag = match heap.get(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        fields.get(&0).and_then(|value| value.as_int()).unwrap_or(0)
                    }
                    _ => 0,
                };
                Ok(Value::Int(i32::from(flag != 0)))
            })()),
            ("awaitTermination", "(JLjava/util/concurrent/TimeUnit;)Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }

    /// `Future` minimal.
    pub(crate) fn future_method(
        _heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("get", "()Ljava/lang/Object;")
            | ("get", "(JLjava/util/concurrent/TimeUnit;)Ljava/lang/Object;") => {
                Some(Ok(Value::Int(0)))
            }
            ("isDone", "()Z") | ("isCancelled", "()Z") => Some(Ok(Value::Int(1))),
            ("cancel", "(Z)Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }

    pub(crate) fn new_executor(heap: &mut Heap) -> Value {
        let reference = heap.alloc(Object::Instance {
            type_name: "Ljava/util/concurrent/ExecutorService;".to_owned(),
            fields: std::collections::HashMap::new(),
        });
        if let Some(index) = reference.as_ref() {
            let _ = Self::reset_queue(heap, "Ljava/util/concurrent/ExecutorService;", index);
        }
        reference
    }

    pub(crate) fn new_future(heap: &mut Heap) -> Value {
        heap.alloc(Object::Instance {
            type_name: "Ljava/util/concurrent/Future;".to_owned(),
            fields: std::collections::HashMap::new(),
        })
    }

    pub(crate) fn mark_shutdown(
        heap: &mut Heap,
        owner: &str,
        reference: u32,
    ) -> Result<(), String> {
        match heap.get_mut(reference) {
            Some(Object::Instance { type_name, fields }) if type_name == owner => {
                fields.insert(0, Value::Int(1));
                Ok(())
            }
            _ => Err(format!("objek bukan {owner}")),
        }
    }

    /// `java.lang.Thread` minimal: satu thread utama tanpa penjadwalan nyata.
    pub(crate) fn thread_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("currentThread", "()Ljava/lang/Thread;") => {
                let name = heap.alloc(Object::String("main".to_string()));
                let mut fields = std::collections::HashMap::new();
                fields.insert(0, name);
                Some(Ok(heap.alloc(Object::Instance {
                    type_name: "Ljava/lang/Thread;".to_string(),
                    fields,
                })))
            }
            ("getName", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                Ok(Self::thread_name(heap, reference).unwrap_or(Value::Int(0)))
            })()),
            ("setName", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let name = args.get(1).copied().ok_or("setName butuh nama")?;
                match heap.get_mut(reference) {
                    Some(Object::Instance { fields, .. }) => {
                        fields.insert(0, name);
                        Ok(Value::Int(0))
                    }
                    _ => Err("objek bukan Thread".to_string()),
                }
            })()),
            ("getId", "()J") => Some(Ok(Value::from_long(1))),
            ("toString", "()Ljava/lang/String;") => {
                let name = Self::this_ref(args)
                    .ok()
                    .and_then(|reference| Self::thread_name(heap, reference))
                    .and_then(|value| value.as_ref())
                    .and_then(|text| heap.string(text))
                    .unwrap_or("main")
                    .to_owned();
                Some(Ok(
                    heap.alloc(Object::String(format!("Thread[{name},5,main]")))
                ))
            }
            ("sleep", "(J)V") => Some(Ok(Value::Int(0))),
            ("interrupted", "()Z") | ("isInterrupted", "()Z") => Some(Ok(Value::Int(0))),
            ("setDefaultUncaughtExceptionHandler", _) | ("setUncaughtExceptionHandler", _) => {
                Some(Ok(Value::Int(0)))
            }
            ("getDefaultUncaughtExceptionHandler", _) | ("getUncaughtExceptionHandler", _) => {
                let handler = heap.alloc(Object::Instance {
                    type_name: "Ljava/lang/Thread$UncaughtExceptionHandler;".to_string(),
                    fields: std::collections::HashMap::new(),
                });
                Some(Ok(handler))
            }
            ("getStackTrace", "()[Ljava/lang/StackTraceElement;") => {
                Some(Ok(heap.alloc(Object::Array {
                    element_type: "Ljava/lang/StackTraceElement;".to_string(),
                    elements: Vec::new(),
                })))
            }
            ("uncaughtException", "(Ljava/lang/Thread;Ljava/lang/Throwable;)V") => {
                Some(Ok(Value::Int(0)))
            }
            _ => None,
        }
    }

    pub(crate) fn thread_name(heap: &Heap, reference: u32) -> Option<Value> {
        match heap.get(reference)? {
            Object::Instance { fields, .. } => fields.get(&0).copied(),
            _ => None,
        }
    }

    /// `ReentrantLock` kooperatif.
    pub(crate) fn lock_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") | ("<init>", "(Z)V") => Some(Ok(Value::Int(0))),
            ("lock", "()V") | ("lockInterruptibly", "()V") | ("unlock", "()V") => {
                Some(Ok(Value::Int(0)))
            }
            ("tryLock", "()Z") | ("tryLock", "(JLjava/util/concurrent/TimeUnit;)Z") => {
                Some(Ok(Value::Int(1)))
            }
            ("isLocked", "()Z") | ("isHeldByCurrentThread", "()Z") => Some(Ok(Value::Int(0))),
            ("getHoldCount", "()I") => Some(Ok(Value::Int(0))),
            ("newCondition", "()Ljava/util/concurrent/locks/Condition;") => Some(Ok(
                Self::framework_instance(heap, "Ljava/util/concurrent/locks/Condition;"),
            )),
            _ => None,
        }
    }

    /// `Condition`: menunggu dan membangunkan tidak punya arti pada satu thread.
    pub(crate) fn condition_method(method: &str, signature: &str) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("await", "()V")
            | ("awaitUninterruptibly", "()V")
            | ("signal", "()V")
            | ("signalAll", "()V") => Some(Ok(Value::Int(0))),
            ("await", "(JLjava/util/concurrent/TimeUnit;)Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }
    /// Timer kooperatif.
    pub(crate) fn timer_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V")
            | ("<init>", "(Z)V")
            | ("<init>", "(Ljava/lang/String;)V")
            | ("<init>", "(Ljava/lang/String;Z)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                Self::reset_queue(heap, "Ljava/util/Timer;", reference)?;
                Ok(Value::Int(0))
            })()),
            ("schedule", "(Ljava/util/TimerTask;J)V")
            | ("schedule", "(Ljava/util/TimerTask;JJ)V")
            | ("scheduleAtFixedRate", "(Ljava/util/TimerTask;J)V")
            | ("scheduleAtFixedRate", "(Ljava/util/TimerTask;JJ)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let task = args.get(1).copied().ok_or("schedule butuh TimerTask")?;
                Self::push_to_queue(heap, "Ljava/util/Timer;", reference, task)?;
                Ok(Value::Int(0))
            })()),
            ("cancel", "()V") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get_mut(reference) {
                    Some(Object::Instance { type_name, fields })
                        if type_name == "Ljava/util/Timer;" =>
                    {
                        fields.insert(0, Value::Int(1));
                        fields.insert(1, Value::Int(0));
                        Ok(Value::Int(0))
                    }
                    _ => Err("objek bukan Timer".to_string()),
                }
            })()),
            ("purge", "()I") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// Anggota `TimerTask` yang tidak membutuhkan penjadwal.
    pub(crate) fn timer_task_method(
        _heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some(Ok(Value::Int(0))),
            ("cancel", "()V") => Some(Ok(Value::Int(0))),
            ("scheduledExecutionTime", "()J") => Some(Ok(Value::from_long(0))),
            _ => None,
        }
    }
}
