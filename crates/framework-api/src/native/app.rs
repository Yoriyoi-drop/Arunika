use arunika_dex_engine::{Heap, NativeException, Object, Value};
use arunika_sandbox_manager::SandboxError;
use std::path::Path;

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// Method `android.app.Activity` yang belum punya efek samping di runtime.
    pub(crate) fn activity_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        let app_dir = self.app_dir.as_deref();
        let package = self.manifest.package.as_deref();
        #[allow(unreachable_patterns)]
        match (method, signature) {
            ("checkCallingOrSelfPermission", "(Ljava/lang/String;)I")
            | ("checkCallingPermission", "(Ljava/lang/String;)I")
            | ("checkSelfPermission", "(Ljava/lang/String;)I") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let granted = self.permission_granted(&name);
                Ok(Value::Int(if granted { 0 } else { -1 }))
            })()),
            ("checkPermission", "(Ljava/lang/String;II)I") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let granted = self.permission_granted(&name);
                Ok(Value::Int(if granted { 0 } else { -1 }))
            })()),
            (
                "getSharedPreferences",
                "(Ljava/lang/String;I)Landroid/content/SharedPreferences;",
            ) => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let mut cache = self
                    .prefs
                    .lock()
                    .map_err(|_| "cache preferensi rusak".to_string())?;
                if let Some(value) = cache.get(&name) {
                    return Ok(*value);
                }
                let map = Self::make_map(heap, "Landroid/content/SharedPreferences;");
                cache.insert(name, map);
                Ok(map)
            })()),
            ("getApplicationContext", "()Landroid/content/Context;")
            | ("getBaseContext", "()Landroid/content/Context;") => {
                Some(Self::this_ref(args).map(Value::Ref))
            }
            ("getPackageName", "()Ljava/lang/String;") => match package {
                Some(package) => Some(Ok(heap.alloc(Object::String(package.to_string())))),
                None => Some(Ok(Value::Int(0))),
            },
            ("getPackageManager", "()Landroid/content/pm/PackageManager;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/content/pm/PackageManager;"),
            )),
            ("getApplication", "()Landroid/app/Application;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/app/Application;"),
            )),
            ("getResources", "()Landroid/content/res/Resources;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/content/res/Resources;"),
            )),
            ("getAssets", "()Landroid/content/res/AssetManager;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/content/res/AssetManager;"),
            )),
            ("getContentResolver", "()Landroid/content/ContentResolver;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/content/ContentResolver;"),
            )),
            ("getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let descriptor = match name.as_str() {
                    "window" => "Landroid/view/WindowManager;",
                    "connectivity" => "Landroid/net/ConnectivityManager;",
                    "telephony" => "Landroid/telephony/TelephonyManager;",
                    "wifi" => "Landroid/net/wifi/WifiManager;",
                    "audio" => "Landroid/media/AudioManager;",
                    "activity" => "Landroid/app/ActivityManager;",
                    "power" => "Landroid/os/PowerManager;",
                    "vibrator" => "Landroid/os/Vibrator;",
                    "notification" => "Landroid/app/NotificationManager;",
                    "clipboard" => "Landroid/content/ClipboardManager;",
                    "layout_inflater" => "Landroid/view/LayoutInflater;",
                    "location" => "Landroid/location/LocationManager;",
                    _ => return Ok(Value::Int(0)),
                };
                Ok(Self::framework_instance(heap, descriptor))
            })(
            )),
            ("getWindowManager", "()Landroid/view/WindowManager;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/view/WindowManager;"),
            )),
            ("getFilesDir", "()Ljava/io/File;") => Some(Self::app_file(heap, app_dir, "files")),
            ("getCacheDir", "()Ljava/io/File;") | ("getExternalCacheDir", "()Ljava/io/File;") => {
                Some(Self::app_file(heap, app_dir, "cache"))
            }
            ("getExternalFilesDir", "(Ljava/lang/String;)Ljava/io/File;") => Some((|| {
                let Some(root) = app_dir else {
                    return Ok(Value::Int(0));
                };
                let sub = args
                    .get(1)
                    .and_then(|value| value.as_ref())
                    .and_then(|text| heap.string(text))
                    .map(|text| text.to_owned());
                let mut path = root.join("files");
                if let Some(sub) = sub {
                    if sub.contains('/') || sub.contains('\\') || sub == ".." {
                        return Err(format!("subdirektori tidak valid: {sub}"));
                    }
                    path = path.join(sub);
                }
                Ok(Self::make_file(heap, path.to_string_lossy().into_owned()))
            })()),
            ("openFileInput", "(Ljava/lang/String;)Ljava/io/FileInputStream;") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let data = self.require_file_system()?.read(&name).map_err(|error| {
                    let class = match error {
                        SandboxError::PathEscape(_) => "Ljava/lang/SecurityException;",
                        _ => "Ljava/io/FileNotFoundException;",
                    };
                    NativeException::new(class, format!("{name}: {error}")).encode()
                })?;
                Ok(heap.alloc(Object::Stream {
                    type_name: "Ljava/io/FileInputStream;".to_string(),
                    name,
                    data,
                    position: 0,
                }))
            })(
            )),
            ("openFileOutput", "(Ljava/lang/String;I)Ljava/io/FileOutputStream;") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                let mode = Self::int_arg(args, 2)?;
                let file_system = self.require_file_system()?;
                let data = if mode & 0x8000 != 0 {
                    file_system.read(&name).unwrap_or_default()
                } else {
                    Vec::new()
                };
                let position = data.len();
                Ok(heap.alloc(Object::Stream {
                    type_name: "Ljava/io/FileOutputStream;".to_string(),
                    name,
                    data,
                    position,
                }))
            })(
            )),
            ("deleteFile", "(Ljava/lang/String;)Z") => Some((|| {
                let name = Self::string_arg(heap, args, 1)?;
                match self.require_file_system()?.remove(&name) {
                    Ok(()) => Ok(Value::Int(1)),
                    Err(_) => Ok(Value::Int(0)),
                }
            })()),
            ("fileList", "()[Ljava/lang/String;") => Some((|| {
                let names = self
                    .require_file_system()?
                    .list()
                    .map_err(|error| error.to_string())?;
                let mut elements = Vec::with_capacity(names.len());
                for name in names {
                    elements.push(heap.alloc(Object::String(name)));
                }
                Ok(heap.alloc(Object::Array {
                    element_type: "Ljava/lang/String;".to_string(),
                    elements,
                }))
            })()),
            ("setTheme", "(I)V")
            | ("setTheme", "(Landroid/content/res/Resources$Theme;)V")
            | ("setContentView", "(I)V")
            | ("setContentView", "(Landroid/view/View;)V")
            | ("setContentView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V")
            | ("setRequestedOrientation", "(I)V")
            | ("setTitle", "(Ljava/lang/CharSequence;)V")
            | ("setTitle", "(I)V")
            | ("finish", "()V")
            | ("addContentView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V") => {
                let view_ref = args.get(1).and_then(|value| value.as_ref());
                let mut window = self.window.lock().expect("kunci jendela");
                if window.width == 0 {
                    window.width = super::VIRTUAL_WIDTH as u32;
                }
                if window.height == 0 {
                    window.height = super::VIRTUAL_HEIGHT as u32;
                }

                let root_id = if let Some(reference) = view_ref {
                    self.ensure_view_node(reference, "android.view.View")
                } else {
                    self.view_hierarchy
                        .lock()
                        .expect("kunci hierarki view")
                        .add_view(
                            arunika_view_engine::View::new(
                                1,
                                "android.widget.FrameLayout",
                                arunika_view_engine::ViewKind::ViewGroup,
                            )
                            .with_layout_params(arunika_view_engine::LayoutParams::match_parent()),
                            None,
                        )
                        .unwrap_or(1)
                };
                {
                    let mut hierarchy = self.view_hierarchy.lock().expect("kunci hierarki view");
                    let _ = hierarchy.set_root(root_id);
                }

                let window_width = window.width.max(1);
                let window_height = window.height.max(1);

                // Buat bitmap offscreen untuk window (hitam, tanpa
                // placeholder warna). Konten asli dari aplikasi
                // (Canvas.draw*) ditulis ke heap bitmap lain dan
                // disinkronkan ke GraphicsEngine lewat record_draw;
                // presentasi memilih bitmap dengan piksel non-hitam.
                // Jika tidak ada konten non-hitam (mis. aplikasi Unity/
                // EGL yang tidak bisa ditangkap via Canvas), fallback ke
                // bitmap hitam ini — bukan gradien pelangi yang menyamar
                // sebagai konten asli.
                let bitmap_result = self
                    .graphics_engine
                    .lock()
                    .expect("kunci engine grafis")
                    .buat_bitmap(window_width, window_height);
                let bitmap_created = bitmap_result.is_ok();
                let bitmap_id = bitmap_result.unwrap_or(0);
                if bitmap_created
                    && let Some(bitmap) = self
                        .graphics_engine
                        .lock()
                        .expect("kunci engine grafis")
                        .bitmap_mut(bitmap_id)
                {
                    // Isi bitmap dengan hitam (nol), bukan gradien warna.
                    for p in bitmap.piksel.chunks_mut(4) {
                        p[0] = 0;
                        p[1] = 0;
                        p[2] = 0;
                        p[3] = 0xFF;
                    }
                }

                // Tandai bitmap ini sebagai konten presentable (asli dari APK),
                // tetapi hanya jika belum ada surface EGL/GLES yang menetapkannya.
                // Jangan timpa bitmap presentable yang sudah ditetapkan oleh
                // eglCreateWindowSurface/eglSwapBuffers — itu akan menggantikan
                // konten asli dari aplikasi native (mis. Unity via GLES) dengan
                // bitmap hitam dari setContentView.
                if self
                    .presentable_bitmap_id
                    .lock()
                    .expect("kunci bitmap presentable")
                    .is_none()
                {
                    *self
                        .presentable_bitmap_id
                        .lock()
                        .expect("kunci bitmap presentable") = Some(bitmap_id);
                }

                let view_count = self
                    .view_hierarchy
                    .lock()
                    .expect("kunci hierarki view")
                    .len();
                let bounds = self
                    .view_hierarchy
                    .lock()
                    .expect("kunci hierarki view")
                    .layout(window_width as i32, window_height as i32);

                window.present = true;
                window.view_count = view_count;
                window.draw_calls = bounds.len() as u64;
                let _ = bitmap_created;
                Some(Ok(Value::Int(0)))
            }
            ("requestWindowFeature", "(I)Z") => Some(Ok(Value::Int(1))),
            ("isFinishing", "()Z") | ("isDestroyed", "()Z") => Some(Ok(Value::Int(0))),
            ("getTitle", "()Ljava/lang/CharSequence;") => {
                Some(Ok(heap.alloc(Object::String(String::new()))))
            }
            ("findViewById", "(I)Landroid/view/View;") => Some(Ok(Value::Int(0))),
            ("setContentView", "(Landroid/view/View;)V") => Some((|| {
                let view_ref = args
                    .get(1)
                    .and_then(|value| value.as_ref())
                    .ok_or("setContentView butuh View")?;
                let view_class = heap
                    .get(view_ref)
                    .map(|o| match o {
                        Object::Instance { type_name, .. } => type_name.clone(),
                        _ => "Landroid/view/View;".to_string(),
                    })
                    .unwrap_or_else(|| "Landroid/view/View;".to_string());
                let node_id = self.ensure_view_node(view_ref, &view_class);
                let mut state = self.window.lock().expect("kunci jendela");
                state.present = true;
                // Render hierarki layout ke bitmap offscreen.
                let bounds = self.render_layout_to_bitmap(heap, node_id);
                state.draw_calls = bounds.len() as u64;
                state.view_count = self.view_hierarchy.lock().expect("kunci hierarki").len();
                Ok(Value::Int(0))
            })()),
            ("getWindow", "()Landroid/view/Window;") => {
                let mut state = self.window.lock().expect("kunci jendela");
                state.present = true;
                Some(Ok(Self::framework_instance(heap, "Landroid/view/Window;")))
            }
            ("getIntent", "()Landroid/content/Intent;") => Some(Ok(Value::Int(0))),
            ("startActivity", "(Landroid/content/Intent;)V")
            | ("startActivityForResult", "(Landroid/content/Intent;I)V") => Some(Ok(Value::Int(0))),
            ("sendBroadcast", "(Landroid/content/Intent;)V")
            | ("sendBroadcast", "(Landroid/content/Intent;Ljava/lang/String;)V")
            | ("sendOrderedBroadcast", "(Landroid/content/Intent;Ljava/lang/String;)V")
            | ("startService", "(Landroid/content/Intent;)Landroid/content/ComponentName;")
            | ("stopService", "(Landroid/content/Intent;)Z")
            | ("bindService", "(Landroid/content/Intent;Landroid/content/ServiceConnection;I)Z")
            | ("unbindService", "(Landroid/content/ServiceConnection;)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("onActivityResult", "(IILandroid/content/Intent;)V") => Some(Ok(Value::Int(0))),
            ("startIntentSender", "(Landroid/content/IntentSender;IIIIII)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("runOnUiThread", "(Ljava/lang/Runnable;)V") => Some((|| {
                let task = args.get(1).copied().ok_or("runOnUiThread butuh Runnable")?;
                let handler = Self::framework_instance(heap, "Landroid/os/Handler;");
                let reference = handler.as_ref().ok_or("Handler tidak teralokasi")?;
                Self::reset_queue(heap, "Landroid/os/Handler;", reference)?;
                Self::push_to_queue(heap, "Landroid/os/Handler;", reference, task)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "()V")
            | ("onCreate", "(Landroid/os/Bundle;)V")
            | ("onStart", "()V")
            | ("onResume", "()V")
            | ("onPause", "()V")
            | ("onStop", "()V")
            | ("onDestroy", "()V")
            | ("onRestart", "()V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    pub(crate) fn app_file(
        heap: &mut Heap,
        app_dir: Option<&Path>,
        sub: &str,
    ) -> Result<Value, String> {
        match app_dir {
            Some(root) => Ok(Self::make_file(
                heap,
                root.join(sub).to_string_lossy().into_owned(),
            )),
            None => Ok(Value::Int(0)),
        }
    }

    pub(crate) fn file_path(heap: &Heap, args: &[Value]) -> Result<String, String> {
        let reference = Self::this_ref(args)?;
        match heap.get(reference) {
            Some(Object::Instance { fields, .. }) => fields
                .get(&0)
                .and_then(|value| value.as_ref())
                .and_then(|text| heap.string(text))
                .map(|text| text.to_owned())
                .ok_or_else(|| "File tanpa path".to_string()),
            Some(_) => Err("objek bukan File".to_string()),
            None => Err("objek File tidak ada di heap".to_string()),
        }
    }

    pub(crate) fn make_map(heap: &mut Heap, type_name: &str) -> Value {
        heap.alloc(Object::Map {
            type_name: type_name.to_string(),
            entries: Vec::new(),
        })
    }

    pub(crate) fn make_file(heap: &mut Heap, path: String) -> Value {
        let text = heap.alloc(Object::String(path));
        let mut fields = std::collections::HashMap::new();
        fields.insert(0u32, text);
        heap.alloc(Object::Instance {
            type_name: "Ljava/io/File;".to_string(),
            fields,
        })
    }

    /// `java.io.File`: hanya operasi path.
    pub(crate) fn file_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        #[allow(unreachable_patterns)]
        match (method, signature) {
            ("<init>", "(Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let path = Self::string_arg(heap, args, 1)?;
                Self::set_file_path(heap, reference, path)?;
                Ok(Value::Int(0))
            })()),
            ("<init>", "(Ljava/io/File;Ljava/lang/String;)V") => Some((|| {
                let reference = Self::this_ref(args)?;
                let parent = Self::string_arg(heap, args, 1)?;
                let child = Self::string_arg(heap, args, 2)?;
                Self::set_file_path(heap, reference, format!("{parent}/{child}"))?;
                Ok(Value::Int(0))
            })()),
            ("getPath", "()Ljava/lang/String;") | ("toString", "()Ljava/lang/String;") => {
                Some((|| {
                    let path = Self::file_path(heap, args)?;
                    Ok(heap.alloc(Object::String(path)))
                })())
            }
            ("getAbsolutePath", "()Ljava/lang/String;") => Some((|| {
                let path = Self::file_path(heap, args)?;
                let absolute = if path.starts_with('/') {
                    path
                } else {
                    format!("/{path}")
                };
                Ok(heap.alloc(Object::String(absolute)))
            })()),
            ("getAbsoluteFile", "()Ljava/io/File;") => Some((|| {
                let path = Self::file_path(heap, args)?;
                let absolute = if path.starts_with('/') {
                    path
                } else {
                    format!("/{path}")
                };
                Ok(Self::make_file(heap, absolute))
            })()),
            ("getName", "()Ljava/lang/String;") => Some((|| {
                let path = Self::file_path(heap, args)?;
                let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                Ok(heap.alloc(Object::String(name)))
            })()),
            ("getParent", "()Ljava/lang/String;") => Some((|| {
                let path = Self::file_path(heap, args)?;
                match path.rfind('/') {
                    Some(0) => Ok(heap.alloc(Object::String("/".to_string()))),
                    Some(index) => Ok(heap.alloc(Object::String(path[..index].to_string()))),
                    None => Ok(Value::Int(0)),
                }
            })()),
            ("exists", "()Z")
            | ("isDirectory", "()Z")
            | ("isFile", "()Z")
            | ("mkdir", "()Z")
            | ("mkdirs", "()Z")
            | ("delete", "()Z") => Some(Ok(Value::Int(0))),
            ("length", "()J") => Some(Ok(Value::from_long(0))),
            _ => None,
        }
    }

    pub(crate) fn set_file_path(
        heap: &mut Heap,
        reference: u32,
        path: String,
    ) -> Result<(), String> {
        let text = heap.alloc(Object::String(path));
        match heap.get_mut(reference) {
            Some(Object::Instance { fields, .. }) => {
                fields.insert(0, text);
                Ok(())
            }
            _ => Err("objek bukan File".to_string()),
        }
    }

    pub(crate) fn object_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("<init>", "()V") => Some(Ok(Value::Int(0))),
            ("getClass", "()Ljava/lang/Class;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let descriptor = match heap.get(reference) {
                    Some(Object::Instance { type_name, .. })
                    | Some(Object::List { type_name, .. })
                    | Some(Object::Map { type_name, .. })
                    | Some(Object::Stream { type_name, .. })
                    | Some(Object::Boxed { type_name, .. }) => type_name.clone(),
                    Some(Object::Method { .. }) => "Ljava/lang/reflect/Method;".to_string(),
                    Some(Object::String(_)) => "Ljava/lang/String;".to_string(),
                    Some(Object::Class { .. }) => "Ljava/lang/Class;".to_string(),
                    Some(Object::Array { element_type, .. }) => {
                        format!("[{element_type}")
                    }
                    Some(Object::Bitmap { .. }) => "Landroid/graphics/Bitmap;".to_string(),
                    None => return Err("objek tidak ada di heap".to_string()),
                };
                Ok(heap.alloc(Object::Class { descriptor }))
            })()),
            ("hashCode", "()I") => Some((|| {
                let reference = Self::this_ref(args)?;
                Ok(Value::Int(reference as i32))
            })()),
            ("equals", "(Ljava/lang/Object;)Z") => Some((|| {
                let left = Self::this_ref(args)?;
                let right = args.get(1).and_then(|value| value.as_ref());
                Ok(Value::Int(i32::from(right == Some(left))))
            })()),
            ("toString", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let descriptor = match heap.get(reference) {
                    Some(Object::Instance { type_name, .. })
                    | Some(Object::List { type_name, .. })
                    | Some(Object::Map { type_name, .. })
                    | Some(Object::Stream { type_name, .. })
                    | Some(Object::Boxed { type_name, .. }) => type_name.clone(),
                    Some(Object::Method { .. }) => "Ljava/lang/reflect/Method;".to_string(),
                    Some(Object::String(_)) => "Ljava/lang/String;".to_string(),
                    Some(Object::Class { .. }) => "Ljava/lang/Class;".to_string(),
                    Some(Object::Array { element_type, .. }) => {
                        format!("[{element_type}")
                    }
                    Some(Object::Bitmap { .. }) => "Landroid/graphics/Bitmap;".to_string(),
                    None => return Err("objek tidak ada di heap".to_string()),
                };
                let text = format!("{}@{:x}", Self::java_name(&descriptor), reference);
                Ok(heap.alloc(Object::String(text)))
            })()),
            _ => None,
        }
    }
}
