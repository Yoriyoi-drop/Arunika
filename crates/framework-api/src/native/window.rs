use arunika_dex_engine::{Heap, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `WindowManager` minimal: hanya memberi objek Display virtual.
    pub(crate) fn window_manager_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getDefaultDisplay", "()Landroid/view/Display;") => {
                Some(Ok(Self::framework_instance(heap, "Landroid/view/Display;")))
            }
            _ => None,
        }
    }

    /// `Display` virtual: ukuran dan kerapatan tetap sampai ada jendela nyata.
    pub(crate) fn display_method(method: &str, signature: &str) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getWidth", "()I") => Some(Ok(Value::Int(super::VIRTUAL_WIDTH))),
            ("getHeight", "()I") => Some(Ok(Value::Int(super::VIRTUAL_HEIGHT))),
            ("getRotation", "()I") => Some(Ok(Value::Int(0))),
            ("getRefreshRate", "()F") => Some(Ok(Value::from_float(60.0))),
            ("getRealSize", "(Landroid/graphics/Point;)V") => Some(Ok(Value::Int(0))),
            ("getDensity", "()F") => Some(Ok(Value::from_float(1.0))),
            ("getDensityDpi", "()I") => Some(Ok(Value::Int(160))),
            ("getScaledDensity", "()F") => Some(Ok(Value::from_float(1.0))),
            ("getXdpi", "()F") => Some(Ok(Value::from_float(160.0))),
            ("getYdpi", "()F") => Some(Ok(Value::from_float(160.0))),
            ("getMetrics", "(Landroid/util/DisplayMetrics;)V")
            | ("getRealMetrics", "(Landroid/util/DisplayMetrics;)V") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    pub(crate) fn window_method(
        &self,
        heap: &mut Heap,
        method: &str,
        signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        #[allow(unreachable_patterns)]
        match (method, signature) {
            ("getDecorView", "()Landroid/view/View;") => {
                Some(Ok(Self::framework_instance(heap, "Landroid/view/View;")))
            }
            ("setContentView", "(I)V")
            | ("setContentView", "(Landroid/view/View;)V")
            | ("setContentView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V")
            | ("addContentView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V") => {
                let mut state = self.window.lock().expect("kunci jendela");
                state.present = true;
                if state.width == 0 {
                    state.width = super::VIRTUAL_WIDTH as u32;
                }
                if state.height == 0 {
                    state.height = super::VIRTUAL_HEIGHT as u32;
                }
                Some(Ok(Value::Int(0)))
            }
            ("findViewById", "(I)Landroid/view/View;") => {
                Some(Ok(Self::framework_instance(heap, "Landroid/view/View;")))
            }
            ("setTitle", "(Ljava/lang/CharSequence;)V") | ("setTitle", "(I)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("setFlags", "(II)V") | ("addFlags", "(I)V") | ("clearFlags", "(I)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("getAttributes", "()Landroid/view/WindowManager$LayoutParams;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/view/WindowManager$LayoutParams;"),
            )),
            ("setBackgroundDrawable", "(Landroid/graphics/drawable/Drawable;)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("addView", "(Landroid/view/View;)V")
            | ("addView", "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V") => {
                Some(Ok(Value::Int(0)))
            }
            ("removeView", "(Landroid/view/View;)V") => Some(Ok(Value::Int(0))),
            ("setBackgroundColor", "(I)V") => Some(Ok(Value::Int(0))),
            ("getWidth", "()I") => Some(Ok(Value::Int(0))),
            ("getHeight", "()I") => Some(Ok(Value::Int(0))),
            ("getLeft", "()I") => Some(Ok(Value::Int(0))),
            ("getTop", "()I") => Some(Ok(Value::Int(0))),
            ("getRight", "()I") => Some(Ok(Value::Int(0))),
            ("getBottom", "()I") => Some(Ok(Value::Int(0))),
            ("setPadding", "(IIII)V") => Some(Ok(Value::Int(0))),
            ("getPaddingLeft", "()I") => Some(Ok(Value::Int(0))),
            ("getPaddingTop", "()I") => Some(Ok(Value::Int(0))),
            ("getPaddingRight", "()I") => Some(Ok(Value::Int(0))),
            ("getPaddingBottom", "()I") => Some(Ok(Value::Int(0))),
            ("setEnabled", "(Z)V") => Some(Ok(Value::Int(0))),
            ("isEnabled", "()Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }
}
