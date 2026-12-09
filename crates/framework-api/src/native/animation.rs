use arunika_dex_engine::{Heap, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `android.view.animation.Animation`: animasi tampilan.
    pub(crate) fn animation_method(
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("setDuration", "(J)V")
            | ("setStartOffset", "(J)V")
            | ("setRepeatCount", "(I)V")
            | ("setRepeatMode", "(I)V")
            | ("setFillAfter", "(Z)V")
            | ("setFillBefore", "(Z)V")
            | ("setFillEnabled", "(Z)V")
            | ("setInterpolator", "(Landroid/view/animation/Interpolator;)V")
            | ("getDuration", "()J")
            | ("getStartOffset", "()J")
            | ("getRepeatCount", "()I")
            | ("getRepeatMode", "()I")
            | ("getFillAfter", "()Z")
            | ("getFillBefore", "()Z")
            | ("getFillEnabled", "()Z")
            | ("getInterpolator", "()Landroid/view/animation/Interpolator;")
            | ("initialize", "(IIII)V")
            | ("applyTransformation", "(JLandroid/graphics/Matrix;)Z")
            | ("getTransformation", "(JLandroid/view/animation/Transformation;)Z")
            | ("hasAlpha", "()Z")
            | ("hasScale", "()Z")
            | ("hasTranslation", "()Z")
            | ("willChangeBounds", "()Z")
            | ("willChangeTransformationMatrix", "()Z")
            | ("requestRender", "()V")
            | ("isInitialized", "()Z")
            | ("isInitializedAfterCurrentFrame", "()Z") => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.view.animation.AnimationUtils`: utilitas animasi.
    pub(crate) fn animation_utils_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, _signature) {
            ("<init>", "()V")
            | ("loadAnimation", "(Landroid/content/Context;I)Landroid/view/animation/Animation;")
            | (
                "loadAnimation",
                "(Landroid/content/Context;ILandroid/util/AttributeSet;)Landroid/view/animation/Animation;",
            )
            | (
                "makeInAnimation",
                "(Landroid/content/Context;Z)Landroid/view/animation/Animation;",
            )
            | (
                "makeOutAnimation",
                "(Landroid/content/Context;Z)Landroid/view/animation/Animation;",
            )
            | (
                "makeInDefaultAnimation",
                "(Landroid/content/Context;)Landroid/view/animation/Animation;",
            )
            | (
                "makeOutDefaultAnimation",
                "(Landroid/content/Context;)Landroid/view/animation/Animation;",
            )
            | (
                "loadAnimation",
                "(Landroid/content/Context;ILandroid/view/ViewGroup;)Landroid/view/animation/Animation;",
            ) => Some(Ok(Self::framework_instance(
                heap,
                "Landroid/view/animation/Animation;",
            ))),
            _ => None,
        }
    }
}
