use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(super) fn invoke_static(
        &self,
        class_descriptor: &str,
        method_name: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match class_descriptor {
            "Ljava/lang/Math;" => Self::math_method(method_name, "(I)I", args),
            _ => None,
        }
    }

    pub(super) fn invoke_described(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        method_name: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match class_descriptor {
            "Ljava/lang/Math;" => Self::math_method(method_name, signature, args),
            "Ljava/lang/String;" => Self::string_method(heap, method_name, signature, args),
            "Ljava/lang/Integer;" => Self::integer_method(heap, method_name, signature, args),
            "Ljava/lang/Long;" => Self::long_method(heap, method_name, signature, args),
            "Ljava/lang/StringBuilder;" => Self::builder_method(heap, method_name, signature, args),
            "Ljava/lang/Class;" => Self::class_method(heap, method_name, signature, args),
            "Ljava/lang/reflect/Method;" => {
                Self::reflect_method(heap, method_name, signature, args)
            }
            "Ljava/util/Objects;" => Self::objects_method(heap, method_name, signature, args),
            "Ljava/util/Arrays;" => Self::arrays_method(heap, method_name, signature, args),
            "Ljava/util/UUID;" => Self::uuid_method(heap, method_name, signature, args),
            "Ljava/lang/Thread;" => Self::thread_method(heap, method_name, signature, args),
            "Ljava/util/ArrayList;"
            | "Ljava/util/LinkedList;"
            | "Ljava/util/AbstractList;"
            | "Ljava/util/List;"
            | "Ljava/util/Collection;"
            | "Ljava/util/Queue;"
            | "Ljava/util/Deque;" => {
                Self::list_method(heap, class_descriptor, method_name, signature, args)
            }
            "Ljava/util/HashMap;"
            | "Ljava/util/LinkedHashMap;"
            | "Ljava/util/concurrent/ConcurrentHashMap;"
            | "Ljava/util/concurrent/ConcurrentMap;"
            | "Ljava/util/Map;"
            | "Ljava/util/AbstractMap;" => {
                Self::map_method(heap, class_descriptor, method_name, signature, args)
            }
            "Ljava/util/Timer;" => Self::timer_method(heap, method_name, signature, args),
            "Landroid/os/Looper;" => Self::looper_method(heap, method_name, signature, args),
            "Landroid/os/Handler;" => Self::handler_method(heap, method_name, signature, args),
            "Landroid/os/HandlerThread;" => {
                Self::handler_thread_method(method_name, signature, args)
            }
            "Landroid/os/Message;" => Self::message_method(method_name, signature, args),
            "Landroid/os/AsyncTask;" => Self::async_task_method(method_name, signature, args),
            "Landroid/os/Process;" => Self::process_method(method_name, signature),
            "Landroid/os/Build;" => Self::build_method(method_name, signature, args),
            "Landroid/net/Uri;" => Self::uri_method(method_name, signature, args),
            "Ljava/net/URLEncoder;" | "Ljava/net/URLDecoder;" => {
                Self::url_method(heap, method_name, signature, args)
            }
            "Ljava/lang/System;" => Self::system_method(heap, method_name, signature, args),
            "Landroid/app/Activity;"
            | "Landroid/content/Context;"
            | "Landroid/app/Application;" => {
                self.activity_method(heap, method_name, signature, args)
            }
            "Landroid/view/WindowManager;" => {
                Self::window_manager_method(heap, method_name, signature)
            }
            "Landroid/view/Display;" => Self::display_method(method_name, signature),
            "Ljava/math/BigInteger;" => {
                Self::big_integer_method(heap, method_name, signature, args)
            }
            "Landroid/content/ContentResolver;" => {
                Self::content_resolver_method(method_name, signature)
            }
            "Landroid/content/ContentValues;" => {
                Self::content_values_method(heap, method_name, signature, args)
            }
            "Landroid/content/ClipboardManager;" => {
                self.clipboard_manager_method(heap, method_name, signature, args)
            }
            "Landroid/net/wifi/WifiManager;" => {
                Self::wifi_manager_method(heap, method_name, signature)
            }
            "Landroid/net/wifi/WifiInfo;" => Self::wifi_info_method(heap, method_name, signature),
            "Landroid/bluetooth/BluetoothAdapter;" => {
                Self::bluetooth_adapter_method(method_name, signature, args)
            }
            "Landroid/bluetooth/BluetoothDevice;" => {
                Self::bluetooth_device_method(method_name, signature, args)
            }
            "Landroid/telephony/TelephonyManager;" => {
                Self::telephony_method(heap, method_name, signature)
            }
            "Landroid/content/pm/PackageManager;" => {
                self.pm_method(heap, method_name, signature, args)
            }
            "Landroid/os/Bundle;" => Self::bundle_method(heap, method_name, signature, args),
            "Landroid/util/Log;" => Self::log_method(heap, method_name, signature, args),
            "Landroid/content/SharedPreferences;" => {
                Self::prefs_method(heap, method_name, signature, args)
            }
            "Landroid/content/SharedPreferences$Editor;" => {
                Self::editor_method(heap, method_name, signature, args)
            }
            "Ljava/lang/Object;" => Self::object_method(heap, method_name, signature, args),
            "Landroid/view/Window;" => self.window_method(heap, method_name, signature, args),
            "Landroid/graphics/Canvas;" => self.canvas_method(heap, method_name, signature, args),
            "Landroid/graphics/Bitmap;" => self.bitmap_method(heap, method_name, signature, args),
            "Landroid/graphics/Path;" => self.path_method(heap, method_name, signature, args),
            "Landroid/app/Dialog;" => Self::dialog_method(heap, method_name, signature, args),
            "Landroid/content/ComponentName;" => {
                Self::component_name_method(heap, method_name, signature, args)
            }
            "Landroid/content/ServiceConnection;" => {
                Self::service_connection_method(method_name, signature, args)
            }
            "Landroid/content/BroadcastReceiver;" => {
                Self::broadcast_receiver_method(method_name, signature, args)
            }
            "Landroid/content/IntentFilter;" => {
                Self::intent_filter_method(heap, method_name, signature, args)
            }
            "Landroid/os/SystemClock;" => Self::system_clock_method(method_name, signature, args),
            "Landroid/view/animation/Animation;" => {
                Self::animation_method(method_name, signature, args)
            }
            "Landroid/view/animation/AnimationUtils;" => {
                Self::animation_utils_method(heap, method_name, signature, args)
            }
            "Landroid/view/InputEvent;" | "Landroid/view/KeyEvent;" => {
                self.key_event_method(heap, class_descriptor, method_name, signature, args)
            }
            "Landroid/view/MotionEvent;" => {
                Self::motion_event_method(heap, method_name, signature, args)
            }
            "android/opengl/GLSurfaceView;" => {
                self.gl_surface_view_method(heap, method_name, signature, args)
            }
            "android/opengl/GLES20;" => self.gles20_method(heap, method_name, signature, args),
            "Landroid/view/SurfaceView;" => {
                self.surface_view_method(heap, method_name, signature, args)
            }
            "Landroid/view/SurfaceHolder;" => {
                self.surface_holder_method(heap, method_name, signature, args)
            }
            "Ljava/io/File;" => Self::file_method(heap, method_name, signature, args),
            "Ljava/io/FileInputStream;"
            | "Ljava/io/FileOutputStream;"
            | "Ljava/io/InputStream;"
            | "Ljava/io/OutputStream;"
            | "Ljava/io/BufferedInputStream;"
            | "Ljava/io/BufferedOutputStream;" => {
                self.stream_method(heap, method_name, signature, args)
            }
            "Ljava/io/FileReader;"
            | "Ljava/io/FileWriter;"
            | "Ljava/io/BufferedReader;"
            | "Ljava/io/BufferedWriter;" => {
                self.text_stream_method(heap, class_descriptor, method_name, signature, args)
            }
            "Landroid/content/res/Resources;" => {
                self.resources_method(heap, method_name, signature, args)
            }
            "Landroid/content/res/AssetManager;" => {
                self.asset_manager_method(heap, method_name, signature, args)
            }
            "Ljava/util/concurrent/locks/ReentrantLock;" | "Ljava/util/concurrent/locks/Lock;" => {
                Self::lock_method(heap, method_name, signature, args)
            }
            "Ljava/util/concurrent/locks/Condition;" => {
                Self::condition_method(method_name, signature)
            }
            "Landroid/net/LocalSocket;" => {
                Self::local_socket_method(heap, method_name, signature, args)
            }
            "Landroid/net/LocalSocketAddress;" => {
                Self::local_socket_address_method(heap, method_name, signature, args)
            }
            "Landroid/text/TextUtils;" => {
                Self::text_utils_method(heap, method_name, signature, args)
            }
            "Landroid/view/View;"
            | "Landroid/widget/TextView;"
            | "Landroid/widget/Button;"
            | "Landroid/widget/ImageView;"
            | "Landroid/widget/Toast;" => self.view_method(heap, method_name, signature, args),
            "Landroid/view/ViewGroup;"
            | "Landroid/widget/FrameLayout;"
            | "Landroid/widget/LinearLayout;"
            | "Landroid/widget/RelativeLayout;" => {
                self.view_group_method(heap, method_name, signature, args)
            }
            "Ljava/util/TimerTask;" => Self::timer_task_method(heap, method_name, signature, args),
            "Ljava/util/concurrent/Executors;" => {
                Self::executors_method(heap, method_name, signature, args)
            }
            "Ljava/util/concurrent/ExecutorService;"
            | "Ljava/util/concurrent/Executor;"
            | "Ljava/util/concurrent/ThreadPoolExecutor;"
            | "Ljava/util/concurrent/ScheduledExecutorService;" => {
                Self::executor_method(heap, method_name, signature, args)
            }
            "Ljava/security/MessageDigest;" => {
                Self::message_digest_method(heap, method_name, signature, args)
            }
            "Landroid/provider/Settings$Secure;"
            | "Landroid/provider/Settings$System;"
            | "Landroid/provider/Settings$Global;" => {
                self.settings_method(heap, method_name, signature, args)
            }
            "Ljava/lang/ref/WeakReference;"
            | "Ljava/lang/ref/SoftReference;"
            | "Ljava/lang/ref/Reference;" => {
                Self::weak_reference_method(heap, method_name, signature, args)
            }
            "Ljava/lang/Throwable;"
            | "Ljava/lang/Exception;"
            | "Ljava/lang/RuntimeException;"
            | "Ljava/lang/SecurityException;"
            | "Ljava/io/IOException;"
            | "Ljava/io/FileNotFoundException;" => {
                Self::throwable_method(heap, method_name, signature, args)
            }
            // Fallback: coba panggil method native yang terdaftar melalui JNI
            // (termasuk hasil translasi ELF dari native-bridge).
            _ => self.call_jni_method(heap, class_descriptor, method_name, signature, args),
        }
    }

    /// Field framework yang tidak pernah ditulis kode aplikasi.
    pub(super) fn field_default(
        &self,
        heap: &mut Heap,
        class_descriptor: &str,
        field_name: &str,
    ) -> Option<Value> {
        let manifest = &self.manifest;
        match (class_descriptor, field_name) {
            ("Landroid/content/pm/PackageInfo;", "packageName")
            | ("Landroid/content/pm/ApplicationInfo;", "packageName") => {
                Some(Self::opt_string(heap, manifest.package.as_deref()))
            }
            ("Landroid/content/pm/PackageInfo;", "versionName") => {
                Some(Self::opt_string(heap, manifest.version_name.as_deref()))
            }
            ("Landroid/content/pm/PackageInfo;", "versionCode") => {
                Some(Value::Int(Self::clamp_int(manifest.version_code)))
            }
            ("Landroid/content/pm/ApplicationInfo;", "targetSdkVersion") => {
                Some(Value::Int(manifest.target_sdk.unwrap_or(0)))
            }
            ("Landroid/content/pm/ApplicationInfo;", "minSdkVersion") => {
                Some(Value::Int(manifest.min_sdk.unwrap_or(0)))
            }
            ("Landroid/content/pm/ApplicationInfo;", "metaData") => {
                let mut entries = Vec::with_capacity(manifest.meta_data.len());
                for (name, value) in &manifest.meta_data {
                    let key = heap.alloc(Object::String(name.clone()));
                    let text = heap.alloc(Object::String(value.clone()));
                    entries.push((key, text));
                }
                Some(heap.alloc(Object::Map {
                    type_name: "Landroid/os/Bundle;".to_string(),
                    entries,
                }))
            }
            ("Landroid/util/DisplayMetrics;", "widthPixels") => {
                Some(Value::Int(super::VIRTUAL_WIDTH))
            }
            ("Landroid/util/DisplayMetrics;", "heightPixels") => {
                Some(Value::Int(super::VIRTUAL_HEIGHT))
            }
            ("Landroid/util/DisplayMetrics;", "densityDpi") => Some(Value::Int(super::VIRTUAL_DPI)),
            ("Landroid/util/DisplayMetrics;", "density") => {
                Some(Value::from_float(super::VIRTUAL_DPI as f32 / 160.0))
            }
            ("Landroid/util/DisplayMetrics;", "scaledDensity") => {
                Some(Value::from_float(super::VIRTUAL_DPI as f32 / 160.0))
            }
            ("Landroid/util/DisplayMetrics;", "xdpi")
            | ("Landroid/util/DisplayMetrics;", "ydpi") => {
                Some(Value::from_float(super::VIRTUAL_DPI as f32))
            }
            ("Landroid/view/KeyEvent;", "ACTION_DOWN") => Some(Value::Int(0)),
            ("Landroid/view/KeyEvent;", "ACTION_UP") => Some(Value::Int(1)),
            ("Landroid/view/KeyEvent;", "ACTION_MULTIPLE") => Some(Value::Int(2)),
            ("Landroid/view/KeyEvent;", "KEYCODE_UNKNOWN") => Some(Value::Int(0)),
            ("Landroid/view/KeyEvent;", "KEYCODE_SOFT_LEFT") => Some(Value::Int(1)),
            ("Landroid/view/KeyEvent;", "KEYCODE_SOFT_RIGHT") => Some(Value::Int(2)),
            ("Landroid/view/KeyEvent;", "KEYCODE_HOME") => Some(Value::Int(3)),
            ("Landroid/view/KeyEvent;", "KEYCODE_BACK") => Some(Value::Int(4)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DPAD_UP") => Some(Value::Int(19)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DPAD_DOWN") => Some(Value::Int(20)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DPAD_LEFT") => Some(Value::Int(21)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DPAD_RIGHT") => Some(Value::Int(22)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DPAD_CENTER") => Some(Value::Int(23)),
            ("Landroid/view/KeyEvent;", "KEYCODE_ENTER") => Some(Value::Int(66)),
            ("Landroid/view/KeyEvent;", "KEYCODE_DEL") => Some(Value::Int(67)),
            ("Landroid/view/KeyEvent;", "KEYCODE_MENU") => Some(Value::Int(82)),
            ("Landroid/view/KeyEvent;", "KEYCODE_A") => Some(Value::Int(29)),
            _ => None,
        }
    }

    /// Handler untuk `android.view.SurfaceView` dan `android.view.SurfaceHolder`.
    ///
    /// SurfaceView adalah target rendering utama untuk konten asli APK (mis.
    /// game Unity melalui SurfaceView/TextureView). `lockCanvas()` mengembalikan
    /// Canvas yang menargetkan bitmap surface yang disajikan ke window host;
    /// `unlockCanvasAndPost(canvas)` mempresentasikan bitmap tersebut. Ini
    /// adalah jembatan awal GLES/Vulkan: konten yang digambar melalui Canvas
    /// atau via native render target surface akan tampil di window, bukan
    /// placeholder biru.
    fn surface_view_method(
        &self,
        heap: &mut Heap,
        method_name: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method_name {
            "<init>" => {
                let instance = Self::framework_instance(heap, "Landroid/view/SurfaceView;");
                Some(Ok(instance))
            }
            "getHolder" => {
                let holder = Self::framework_instance(heap, "Landroid/view/SurfaceHolder;");
                Some(Ok(holder))
            }
            _ => None,
        }
    }

    fn surface_holder_method(
        &self,
        heap: &mut Heap,
        method_name: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method_name {
            "lockCanvas" => {
                // Buat bitmap GraphicsEngine nyata yang ditargetkan oleh Canvas,
                // sehingga Canvas.draw* melalui record_draw melukis ke bitmap
                // yang akan disajikan ke window host (bukan Canvas kosong yang
                // tidak memiliki target bitmap, yang menyebabkan tampilan hitam).
                let lebar = super::VIRTUAL_WIDTH as u32;
                let tinggi = super::VIRTUAL_HEIGHT as u32;
                let graphics_id = {
                    let mut g = self.graphics_engine.lock().expect("kunci engine grafis");
                    g.buat_bitmap(lebar, tinggi)
                        .expect("buat bitmap surface berhasil")
                };
                let pixels = vec![0u8; (lebar as usize) * (tinggi as usize) * 4];
                let bitmap_index = match heap.alloc(Object::Bitmap {
                    width: lebar,
                    height: tinggi,
                    pixels,
                }) {
                    Value::Ref(index) => index,
                    _ => return Some(Err("gagal alokasi bitmap surface heap".to_string())),
                };
                self.bitmap_graphics_ids
                    .lock()
                    .expect("kunci pemetaan bitmap")
                    .insert(bitmap_index, graphics_id);
                let canvas_value = Self::framework_instance(heap, "Landroid/graphics/Canvas;");
                let canvas_index = match canvas_value {
                    Value::Ref(index) => index,
                    _ => return Some(Err("gagal alokasi instance Canvas".to_string())),
                };
                if let Some(Object::Instance { fields, .. }) = heap.get_mut(canvas_index) {
                    fields.insert(0, Value::Ref(bitmap_index));
                }
                Some(Ok(canvas_value))
            }
            "unlockCanvasAndPost" => {
                let mut state = match self.window.lock() {
                    Ok(s) => s,
                    Err(e) => return Some(Err(format!("mutex jendela di-poison: {e}"))),
                };
                state.present = true;
                Some(Ok(Value::Int(0)))
            }
            "setFormat" | "setSize" | "setFixedSize" | "setType" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// Handler untuk `android.opengl.GLSurfaceView`.
    ///
    /// GLSurfaceView adalah target rendering native utama untuk konten asli
    /// APK (game Unity melalui OpenGL ES). `eglCreateWindowSurface(w, h)`
    /// membuat surface EGL dengan ukuran window; `eglSwapBuffers()` menandai
    /// konten native terbaru siap disajikan. Loop presentasi host (Fase 1)
    /// akan mengambil bitmap terkini dari `GraphicsEngine` dan
    /// menampilkannya ke window host, bukan placeholder biru.
    fn gl_surface_view_method(
        &self,
        _heap: &mut Heap,
        method_name: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method_name {
            "<init>" => {
                let instance = Self::framework_instance(_heap, "android/opengl/GLSurfaceView;");
                Some(Ok(instance))
            }
            "eglCreateWindowSurface" => {
                if signature == "(II)I" {
                    let lebar = match Self::int_arg(args, 0) {
                        Ok(v) => v as u32,
                        Err(e) => return Some(Err(e)),
                    };
                    let tinggi = match Self::int_arg(args, 1) {
                        Ok(v) => v as u32,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.egl_create_window_surface(lebar, tinggi) {
                        Ok(id) => Some(Ok(Value::Int(id as i32))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("eglCreateWindowSurface butuh (II)I".to_string()))
                }
            }
            "eglSwapBuffers" => {
                if signature == "()V" {
                    match self.egl_swap_buffers_default() {
                        Ok(()) => Some(Ok(Value::Int(1))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("eglSwapBuffers butuh ()V".to_string()))
                }
            }
            _ => None,
        }
    }

    /// Handler untuk `android.opengl.GLES20`.
    ///
    /// Operasi OpenGL ES dasar (`glClearColor`, `glClear`, `glViewport`,
    /// `eglMakeCurrent`) memungkinkan aplikasi native menggambar konten ke
    /// bitmap surface yang akan disajikan ke window host via `eglSwapBuffers`.
    /// Ini adalah jembatan rendering native awal: konten yang digambar melalui
    /// OpenGL ES akan tampil di window, bukan placeholder biru.
    fn gles20_method(
        &self,
        _heap: &mut Heap,
        method_name: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method_name {
            "glClearColor" => {
                if signature == "(FFFF)V" {
                    let r = match Self::float_arg(args, 0) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let g = match Self::float_arg(args, 1) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let b = match Self::float_arg(args, 2) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let a = match Self::float_arg(args, 3) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.gl_clear_color(r, g, b, a) {
                        Ok(()) => Some(Ok(Value::Int(0))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("glClearColor butuh (FFFF)V".to_string()))
                }
            }
            "glClear" => {
                if signature == "(I)V" {
                    let _mask = match Self::int_arg(args, 0) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.gl_clear() {
                        Ok(()) => Some(Ok(Value::Int(0))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("glClear butuh (I)V".to_string()))
                }
            }
            "glViewport" => {
                if signature == "(IIII)V" {
                    let x = match Self::int_arg(args, 0) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let y = match Self::int_arg(args, 1) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let w = match Self::int_arg(args, 2) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let h = match Self::int_arg(args, 3) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.gl_viewport(x, y, w, h) {
                        Ok(()) => Some(Ok(Value::Int(0))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("glViewport butuh (IIII)V".to_string()))
                }
            }
            "eglMakeCurrent" => {
                if signature == "(II)Z" {
                    let surface = match Self::int_arg(args, 0) {
                        Ok(v) => v as u64,
                        Err(e) => return Some(Err(e)),
                    };
                    let _draw = match Self::int_arg(args, 1) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.egl_make_current(surface) {
                        Ok(()) => Some(Ok(Value::Int(1))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("eglMakeCurrent butuh (II)Z".to_string()))
                }
            }
            "glDrawArrays" => {
                if signature == "(III)V" {
                    let mode = match Self::int_arg(args, 0) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let first = match Self::int_arg(args, 1) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let count = match Self::int_arg(args, 2) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.gl_draw_arrays(mode, first, count) {
                        Ok(()) => Some(Ok(Value::Int(0))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("glDrawArrays butuh (III)V".to_string()))
                }
            }
            "glDrawElements" => {
                if signature == "(IIII)V" {
                    let mode = match Self::int_arg(args, 0) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let count = match Self::int_arg(args, 1) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let indices_type = match Self::int_arg(args, 2) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    let offset = match Self::int_arg(args, 3) {
                        Ok(v) => v,
                        Err(e) => return Some(Err(e)),
                    };
                    match self.gl_draw_elements(mode, count, indices_type, offset) {
                        Ok(()) => Some(Ok(Value::Int(0))),
                        Err(e) => Some(Err(e)),
                    }
                } else {
                    Some(Err("glDrawElements butuh (IIII)V".to_string()))
                }
            }
            _ => None,
        }
    }
}
