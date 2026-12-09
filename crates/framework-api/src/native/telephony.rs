use arunika_dex_engine::{Heap, Object, Value};

#[allow(dead_code)]
impl super::AndroidNativeMethods {
    /// `TelephonyManager` virtual: tidak ada SIM.
    pub(crate) fn telephony_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getDeviceId", "()Ljava/lang/String;")
            | ("getImei", "()Ljava/lang/String;")
            | ("getMeid", "()Ljava/lang/String;")
            | ("getSimSerialNumber", "()Ljava/lang/String;")
            | ("getSubscriberId", "()Ljava/lang/String;")
            | ("getLine1Number", "()Ljava/lang/String;")
            | ("getNetworkOperator", "()Ljava/lang/String;")
            | ("getNetworkOperatorName", "()Ljava/lang/String;")
            | ("getSimOperator", "()Ljava/lang/String;")
            | ("getSimOperatorName", "()Ljava/lang/String;")
            | ("getSimCountryIso", "()Ljava/lang/String;")
            | ("getNetworkCountryIso", "()Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String(String::new()))))
            }
            ("getPhoneType", "()I") | ("getNetworkType", "()I") | ("getDataState", "()I") => {
                Some(Ok(Value::Int(0)))
            }
            ("getSimState", "()I") => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }

    /// `WifiManager` virtual.
    pub(crate) fn wifi_manager_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getConnectionInfo", "()Landroid/net/wifi/WifiInfo;") => Some(Ok(
                Self::framework_instance(heap, "Landroid/net/wifi/WifiInfo;"),
            )),
            ("isWifiEnabled", "()Z") => Some(Ok(Value::Int(0))),
            ("setWifiEnabled", "(Z)Z") => Some(Ok(Value::Int(0))),
            ("getWifiState", "()I") => Some(Ok(Value::Int(1))),
            ("startScan", "()Z") => Some(Ok(Value::Int(0))),
            ("getScanResults", "()Ljava/util/List;") => Some(Ok(heap.alloc(Object::List {
                type_name: "Ljava/util/ArrayList;".to_owned(),
                elements: Vec::new(),
            }))),
            _ => None,
        }
    }

    /// `WifiInfo` virtual.
    pub(crate) fn wifi_info_method(
        heap: &mut Heap,
        method: &str,
        signature: &str,
    ) -> Option<Result<Value, String>> {
        match (method, signature) {
            ("getMacAddress", "()Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String(super::VIRTUAL_MAC.to_owned()))))
            }
            ("getSSID", "()Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String("<unknown ssid>".to_owned()))))
            }
            ("getBSSID", "()Ljava/lang/String;") => {
                Some(Ok(heap.alloc(Object::String(super::VIRTUAL_MAC.to_owned()))))
            }
            ("getIpAddress", "()I") | ("getLinkSpeed", "()I") | ("getRssi", "()I") => {
                Some(Ok(Value::Int(0)))
            }
            ("getNetworkId", "()I") => Some(Ok(Value::Int(-1))),
            _ => None,
        }
    }

    /// `android.bluetooth.BluetoothAdapter`: virtual.
    pub(crate) fn bluetooth_adapter_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "getDefaultAdapter" => Some(Ok(Value::Int(0))),
            "isEnabled" => Some(Ok(Value::Int(0))),
            "enable" | "disable" => Some(Ok(Value::Int(0))),
            "startDiscovery" | "cancelDiscovery" => Some(Ok(Value::Int(0))),
            "getName" => None,
            "getAddress" => None,
            _ => None,
        }
    }

    /// `android.bluetooth.BluetoothDevice`: virtual.
    pub(crate) fn bluetooth_device_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "getName" => None,
            "getAddress" => None,
            "getBondState" => Some(Ok(Value::Int(0))),
            "createBond" => Some(Ok(Value::Int(0))),
            "connectGatt" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.database.Cursor`: hasil query hanya direkam dalam sesi.
    pub(crate) fn cursor_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "getCount" => Some(Ok(Value::Int(0))),
            "moveToFirst" | "moveToNext" | "moveToPrevious" | "moveToLast" | "isAfterLast"
            | "isBeforeFirst" => Some(Ok(Value::Int(0))),
            "getColumnIndex" | "getColumnIndexOrThrow" => Some(Ok(Value::Int(0))),
            "getString" | "getInt" | "getLong" | "getFloat" | "getDouble" | "getBlob"
            | "isNull" => Some(Ok(Value::Int(0))),
            "getColumnName" => Some(Ok(Value::Int(0))),
            "getColumnNames" => Some(Ok(heap.alloc(Object::List {
                type_name: "Ljava/util/List;".to_string(),
                elements: Vec::new(),
            }))),
            "close" | "deactivate" | "requery" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.app.ActivityManager`: informasi tugas dan proses hanya dilaporkan dalam sesi.
    pub(crate) fn activity_manager_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "getRunningTasks"
            | "getRunningAppProcesses"
            | "getMemoryInfo"
            | "getServices"
            | "getRecentTasks"
            | "clearApplicationUserData"
            | "restartPackage"
            | "killBackgroundProcesses" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.content.ContentProvider`: akses data konten hanya direkam dalam sesi.
    pub(crate) fn content_provider_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "query" | "insert" | "update" | "delete" | "getType" | "openFile" | "openAssetFile"
            | "canonicalize" | "uncanonicalize" | "getCallingPackage" | "getCallingUserId" => {
                Some(Ok(Value::Int(0)))
            }
            "getStreamTypes" => Some(Ok(heap.alloc(Object::List {
                type_name: "Ljava/util/List;".to_string(),
                elements: Vec::new(),
            }))),
            _ => None,
        }
    }

    /// `android.database.sqlite.SQLiteDatabase`: operasi database SQLite hanya direkam dalam sesi.
    pub(crate) fn sqlite_database_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "query"
            | "insert"
            | "update"
            | "delete"
            | "execSQL"
            | "rawQuery"
            | "beginTransaction"
            | "setTransactionSuccessful"
            | "endTransaction"
            | "close"
            | "isOpen"
            | "getVersion"
            | "setVersion"
            | "getPageSize"
            | "getMaximumPageCount" => Some(Ok(Value::Int(0))),
            "lastInsertRowId" => Some(Ok(Value::from_long(0))),
            _ => None,
        }
    }

    /// `android.app.FragmentManager`: manajemen fragment hanya direkam dalam sesi.
    pub(crate) fn fragment_manager_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "<init>"
            | "beginTransaction"
            | "executePendingTransactions"
            | "popBackStack"
            | "findFragmentById"
            | "findFragmentByTag" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.app.FragmentTransaction`: transaksi fragment hanya direkam dalam sesi.
    pub(crate) fn fragment_transaction_method(
        _method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match _method {
            "<init>"
            | "add"
            | "replace"
            | "remove"
            | "hide"
            | "show"
            | "detach"
            | "attach"
            | "commit"
            | "commitAllowingStateLoss"
            | "addToBackStack"
            | "setTransition" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.net.ConnectivityManager`: status jaringan hanya dilaporkan dalam sesi.
    pub(crate) fn connectivity_manager_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "isActiveNetworkMetered" | "isActiveNetworkValid" => Some(Ok(Value::Int(1))),
            "getActiveNetworkInfo" => Some(Ok(Value::Int(0))),
            "getAllNetworkInfo" => Some(Ok(heap.alloc(Object::List {
                type_name: "Ljava/util/List;".to_string(),
                elements: Vec::new(),
            }))),
            "getDefaultNetworkType" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.app.NotificationManager`: notifikasi hanya direkam dalam sesi.
    pub(crate) fn notification_manager_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "notify" | "cancel" | "cancelAll" => Some(Ok(Value::Int(0))),
            "areNotificationsEnabled" => Some(Ok(Value::Int(1))),
            _ => None,
        }
    }

    /// `android.location.LocationManager`: lokasi hanya dilaporkan dalam sesi.
    pub(crate) fn location_manager_method(
        _heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "isProviderEnabled" => Some(Ok(Value::Int(0))),
            "getLastKnownLocation" => Some(Ok(Value::Int(0))),
            "requestLocationUpdates" | "removeUpdates" => Some(Ok(Value::Int(0))),
            _ => None,
        }
    }

    /// `android.view.LayoutInflater`: inflasi layout XML belum diimplementasi sepenuhnya.
    pub(crate) fn layout_inflater_method(
        heap: &mut Heap,
        method: &str,
        _signature: &str,
        _args: &[Value],
    ) -> Option<Result<Value, String>> {
        match method {
            "inflate" => Some(Ok(Self::framework_instance(heap, "Landroid/view/View;"))),
            _ => None,
        }
    }
}
