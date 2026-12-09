use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    pub(crate) fn class_descriptor(heap: &Heap, args: &[Value]) -> Result<String, String> {
        let reference = Self::this_ref(args)?;
        match heap.get(reference) {
            Some(Object::Class { descriptor }) => Ok(descriptor.clone()),
            _ => Err("objek bukan java.lang.Class".to_string()),
        }
    }

    /// Nama Java dari descriptor; array dan primitif dikembalikan apa adanya.
    pub(crate) fn java_name(descriptor: &str) -> String {
        match descriptor
            .strip_prefix('L')
            .and_then(|rest| rest.strip_suffix(';'))
        {
            Some(class) => class.replace('/', "."),
            None => descriptor.to_owned(),
        }
    }

    pub(crate) fn class_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getName", "()Ljava/lang/String;") => Some((|| {
                let name = Self::java_name(&Self::class_descriptor(heap, args)?);
                Ok(heap.alloc(Object::String(name)))
            })()),
            ("forName", "(Ljava/lang/String;)Ljava/lang/Class;")
            | ("forName", "(Ljava/lang/String;ZLjava/lang/ClassLoader;)Ljava/lang/Class;") => {
                Some((|| {
                    let name = Self::string_arg(heap, args, 0)?;
                    Ok(heap.alloc(Object::Class {
                        descriptor: Self::descriptor_from_java_name(&name),
                    }))
                })())
            }
            ("getCanonicalName", "()Ljava/lang/String;") => Some((|| {
                let name = Self::java_name(&Self::class_descriptor(heap, args)?);
                Ok(heap.alloc(Object::String(name)))
            })()),
            ("getSimpleName", "()Ljava/lang/String;") => Some((|| {
                let name = Self::java_name(&Self::class_descriptor(heap, args)?);
                let simple = name.rsplit('.').next().unwrap_or(&name).to_owned();
                Ok(heap.alloc(Object::String(simple)))
            })()),
            _ => None,
        }
    }

    /// `java.lang.reflect.Method` yang dibuat interpreter.
    pub(crate) fn reflect_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
        args: &[Value],
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getName", "()Ljava/lang/String;") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Method { name, .. }) => {
                        Ok(heap.alloc(Object::String(name.clone())))
                    }
                    _ => Err("objek bukan Method".to_string()),
                }
            })()),
            ("getDeclaringClass", "()Ljava/lang/Class;") => Some((|| {
                let reference = Self::this_ref(args)?;
                match heap.get(reference) {
                    Some(Object::Method { class, .. }) => Ok(heap.alloc(Object::Class {
                        descriptor: class.clone(),
                    })),
                    _ => Err("objek bukan Method".to_string()),
                }
            })()),
            ("getParameterTypes", "()[Ljava/lang/Class;") => Some((|| {
                let reference = Self::this_ref(args)?;
                let parameters = match heap.get(reference) {
                    Some(Object::Method { parameters, .. }) => parameters.clone(),
                    _ => return Err("objek bukan Method".to_string()),
                };
                let mut elements = Vec::with_capacity(parameters.len());
                for descriptor in parameters {
                    elements.push(heap.alloc(Object::Class { descriptor }));
                }
                Ok(heap.alloc(Object::Array {
                    element_type: "Ljava/lang/Class;".to_string(),
                    elements,
                }))
            })()),
            ("setAccessible", "(Z)V") => Some(Ok(Value::Int(0))),
            ("isAccessible", "()Z") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }
}
