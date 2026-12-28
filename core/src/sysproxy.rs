use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProxyEntryState {
    pub enabled: bool,
    pub server: String,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemProxySnapshot {
    pub service: String,
    pub http: ProxyEntryState,
    pub https: ProxyEntryState,
    pub socks: ProxyEntryState,
    pub bypass: Vec<String>,
}

#[cfg(target_os = "macos")]
fn backup_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    Some(home.join(".config").join("seco-next").join("system_proxy_backup.json"))
}

#[cfg(target_os = "macos")]
fn save_backup(snap: &SystemProxySnapshot) -> Result<(), String> {
    let Some(path) = backup_path() else { return Err("无法确定 HOME 目录".into()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("创建配置目录失败: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(snap).map_err(|e| format!("序列化代理快照失败: {e}"))?;
    std::fs::write(&tmp, data).map_err(|e| format!("写入代理备份失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("设置代理备份权限失败: {e}"))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| format!("原子替换代理备份失败: {e}"))?;
    Ok(())
}

/// 原生 SystemConfiguration 只读接口：定位主网络服务并读取代理配置快照，无需调用 route 或 networksetup 查询命令。
#[cfg(target_os = "macos")]
mod native_read {
    use super::{ProxyEntryState, SystemProxySnapshot};
    use core_foundation::base::{CFTypeRef, TCFType};
    use core_foundation::number::CFNumber;
    use core_foundation::string::{CFString, CFStringRef};
    use core_foundation_sys::array::{CFArrayGetCount, CFArrayGetTypeID, CFArrayGetValueAtIndex, CFArrayRef};
    use core_foundation_sys::base::{CFGetTypeID, CFRelease};
    use core_foundation_sys::dictionary::{CFDictionaryGetTypeID, CFDictionaryGetValue, CFDictionaryRef};
    use core_foundation_sys::number::{CFBooleanGetTypeID, CFBooleanGetValue, CFBooleanRef, CFNumberGetTypeID};
    use core_foundation_sys::string::CFStringGetTypeID;
    use std::ffi::c_void;
    use system_configuration::network_configuration::SCNetworkService;
    use system_configuration::preferences::SCPreferences;
    use system_configuration::sys::network_configuration::{
        SCNetworkProtocolGetConfiguration, SCNetworkProtocolRef, SCNetworkServiceCopyProtocol,
        SCNetworkServiceGetEnabled, SCNetworkServiceGetName, SCNetworkServiceGetServiceID,
    };

    struct CfObj(*mut c_void);
    impl Drop for CfObj {
        fn drop(&mut self) {
            unsafe {
                if !self.0.is_null() {
                    CFRelease(self.0 as CFTypeRef);
                }
            }
        }
    }

    pub struct FoundService {
        pub name: String,
        service: SCNetworkService,
    }

    unsafe fn name_of(svc_ref: *const c_void) -> String {
        let p = SCNetworkServiceGetName(svc_ref as _);
        if p.is_null() { String::new() } else { CFString::wrap_under_get_rule(p).to_string() }
    }

    unsafe fn id_of(svc_ref: *const c_void) -> String {
        let p = SCNetworkServiceGetServiceID(svc_ref as _);
        if p.is_null() { String::new() } else { CFString::wrap_under_get_rule(p).to_string() }
    }

    fn find_in_svcs(svcs: &core_foundation::array::CFArray<SCNetworkService>, target: &str) -> Option<SCNetworkService> {
        for s in svcs.iter() {
            let r = s.as_concrete_TypeRef();
            let rp = r as *const c_void;
            if unsafe { name_of(rp) } == target || unsafe { id_of(rp) } == target {
                return Some(unsafe { SCNetworkService::wrap_under_get_rule(r) });
            }
        }
        None
    }

    fn active_service_obj(prefs: &SCPreferences, svcs: &core_foundation::array::CFArray<SCNetworkService>) -> Option<SCNetworkService> {
        let primary_id = unsafe {
            let name = CFString::new("seco-next-dynstore");
            let store_raw = system_configuration::sys::dynamic_store::SCDynamicStoreCreate(
                std::ptr::null(), name.as_concrete_TypeRef(), None, std::ptr::null_mut(),
            );
            if store_raw.is_null() {
                None
            } else {
                let store_guard = CfObj(store_raw as *mut c_void);
                let key = CFString::new("State:/Network/Global/IPv4");
                let val_raw = system_configuration::sys::dynamic_store::SCDynamicStoreCopyValue(
                    store_guard.0 as _, key.as_concrete_TypeRef(),
                );
                if val_raw.is_null() {
                    None
                } else {
                    let val_guard = CfObj(val_raw as *mut c_void);
                    if CFGetTypeID(val_guard.0 as CFTypeRef) != CFDictionaryGetTypeID() {
                        None
                    } else {
                        let pk = CFString::new("PrimaryService");
                        let p = CFDictionaryGetValue(val_guard.0 as CFDictionaryRef, pk.as_concrete_TypeRef() as *const c_void);
                        if p.is_null() || CFGetTypeID(p as CFTypeRef) != CFStringGetTypeID() {
                            None
                        } else {
                            Some(CFString::wrap_under_get_rule(p as CFStringRef).to_string())
                        }
                    }
                }
            }
        };
        if let Some(id) = primary_id {
            if let Some(svc) = find_in_svcs(svcs, &id) {
                return Some(svc);
            }
        }
        for s in svcs.iter() {
            let r = s.as_concrete_TypeRef();
            if unsafe { SCNetworkServiceGetEnabled(r) } != 0 {
                return Some(unsafe { SCNetworkService::wrap_under_get_rule(r) });
            }
        }
        let _ = prefs;
        None
    }

    pub fn find_service(target: Option<&str>) -> Result<FoundService, String> {
        let prefs = SCPreferences::default(&CFString::new("seco-next"));
        let svcs = SCNetworkService::get_services(&prefs);
        let owned = match target {
            Some(t) => find_in_svcs(&svcs, t),
            None => active_service_obj(&prefs, &svcs),
        }
        .ok_or_else(|| match target {
            Some(t) => format!("找不到网络服务: {t}"),
            None => "未找到当前主网络服务".to_string(),
        })?;
        let name = unsafe { name_of(owned.as_concrete_TypeRef() as *const c_void) };
        Ok(FoundService { name, service: owned })
    }

    unsafe fn dict_str(dict: CFDictionaryRef, key: &str) -> String {
        if dict.is_null() { return String::new(); }
        let k = CFString::new(key);
        let v = CFDictionaryGetValue(dict, k.as_concrete_TypeRef() as *const c_void);
        if v.is_null() || CFGetTypeID(v as CFTypeRef) != CFStringGetTypeID() { return String::new(); }
        CFString::wrap_under_get_rule(v as CFStringRef).to_string()
    }

    unsafe fn dict_int(dict: CFDictionaryRef, key: &str) -> i32 {
        if dict.is_null() { return 0; }
        let k = CFString::new(key);
        let v = CFDictionaryGetValue(dict, k.as_concrete_TypeRef() as *const c_void);
        if v.is_null() { return 0; }
        let tid = CFGetTypeID(v as CFTypeRef);
        if tid == CFNumberGetTypeID() {
            CFNumber::wrap_under_get_rule(v as core_foundation::number::CFNumberRef).to_i32().unwrap_or(0)
        } else if tid == CFBooleanGetTypeID() {
            if CFBooleanGetValue(v as CFBooleanRef) { 1 } else { 0 }
        } else {
            0
        }
    }

    unsafe fn read_entry(dict: CFDictionaryRef, en: &str, srv: &str, prt: &str) -> ProxyEntryState {
        ProxyEntryState {
            enabled: dict_int(dict, en) != 0,
            server: dict_str(dict, srv),
            port: dict_int(dict, prt).max(0) as u16,
        }
    }

    unsafe fn read_bypass(dict: CFDictionaryRef) -> Vec<String> {
        let mut out = Vec::new();
        if dict.is_null() { return out; }
        let k = CFString::new("ExceptionsList");
        let v = CFDictionaryGetValue(dict, k.as_concrete_TypeRef() as *const c_void);
        if v.is_null() || CFGetTypeID(v as CFTypeRef) != CFArrayGetTypeID() { return out; }
        let arr = v as CFArrayRef;
        for i in 0..CFArrayGetCount(arr) {
            let item = CFArrayGetValueAtIndex(arr, i);
            if !item.is_null() && CFGetTypeID(item as CFTypeRef) == CFStringGetTypeID() {
                out.push(CFString::wrap_under_get_rule(item as CFStringRef).to_string());
            }
        }
        out
    }

    pub fn read_snapshot(fs: &FoundService) -> Result<SystemProxySnapshot, String> {
        let proto_key = CFString::new("Proxies");
        unsafe {
            let proto_raw = SCNetworkServiceCopyProtocol(fs.service.as_concrete_TypeRef(), proto_key.as_concrete_TypeRef());
            if proto_raw.is_null() {
                return Err(format!("读取网络服务 {} 代理配置失败", fs.name));
            }
            let proto_guard = CfObj(proto_raw as *mut c_void);
            let proto_ref = proto_guard.0 as SCNetworkProtocolRef;
            let dict = SCNetworkProtocolGetConfiguration(proto_ref);
            Ok(SystemProxySnapshot {
                service: fs.name.clone(),
                http: read_entry(dict, "HTTPEnable", "HTTPProxy", "HTTPPort"),
                https: read_entry(dict, "HTTPSEnable", "HTTPSProxy", "HTTPSPort"),
                socks: read_entry(dict, "SOCKSEnable", "SOCKSProxy", "SOCKSPort"),
                bypass: read_bypass(dict),
            })
        }
    }
}

/// 写入持久化系统代理需要 Apple 私有签名 entitlement 或 root；macOS 自带 networksetup 已获系统授权（FlClash 等客户端亦走此通道）。
#[cfg(target_os = "macos")]
fn run_np(args: &[&str]) -> Result<(), String> {
    let bin = if std::path::Path::new("/usr/sbin/networksetup").is_file() { "/usr/sbin/networksetup" } else { "networksetup" };
    let out = std::process::Command::new(bin)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("调用 networksetup 失败: {e}"))?;
    if !out.status.success() {
        return Err(format!("networksetup {:?} 失败: {}", args, String::from_utf8_lossy(&out.stderr)));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn restore_snapshot(snap: &SystemProxySnapshot) -> Result<(), String> {
    let svc = snap.service.as_str();
    for (entry, set_flag, state_flag) in [
        (&snap.http, "-setwebproxy", "-setwebproxystate"),
        (&snap.https, "-setsecurewebproxy", "-setsecurewebproxystate"),
        (&snap.socks, "-setsocksfirewallproxy", "-setsocksfirewallproxystate"),
    ] {
        if !entry.server.is_empty() {
            let port_s = entry.port.to_string();
            run_np(&[set_flag, svc, entry.server.as_str(), port_s.as_str()])?;
        }
        run_np(&[state_flag, svc, if entry.enabled { "on" } else { "off" }])?;
    }
    let mut args: Vec<&str> = vec!["-setproxybypassdomains", svc];
    if snap.bypass.is_empty() {
        args.push("");
    } else {
        for b in &snap.bypass {
            args.push(b.as_str());
        }
    }
    run_np(&args)?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn apply(port: u16) -> Result<SystemProxySnapshot, String> {
    if backup_path().map(|p| p.exists()).unwrap_or(false) {
        restore_backup_if_present()?;
    }
    let fs = native_read::find_service(None)?;
    let snap = native_read::read_snapshot(&fs)?;
    save_backup(&snap)?;

    let svc = snap.service.clone();
    let port_s = port.to_string();
    let res: Result<(), String> = (|| {
        for (set_flag, state_flag) in [
            ("-setwebproxy", "-setwebproxystate"),
            ("-setsecurewebproxy", "-setsecurewebproxystate"),
            ("-setsocksfirewallproxy", "-setsocksfirewallproxystate"),
        ] {
            run_np(&[set_flag, &svc, "127.0.0.1", &port_s])?;
            run_np(&[state_flag, &svc, "on"])?;
        }
        run_np(&["-setproxybypassdomains", &svc, "127.0.0.1", "localhost", "*.local"])?;
        Ok(())
    })();

    if let Err(e) = res {
        let _ = restore_snapshot(&snap);
        if let Some(p) = backup_path() {
            let _ = std::fs::remove_file(p);
        }
        return Err(e);
    }
    Ok(snap)
}

#[cfg(target_os = "macos")]
pub fn restore_backup_if_present() -> Result<bool, String> {
    let Some(path) = backup_path() else { return Ok(false) };
    if !path.exists() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(&path).map_err(|e| format!("读取代理备份失败: {e}"))?;
    let snap: SystemProxySnapshot = serde_json::from_str(&raw).map_err(|e| format!("解析代理备份失败: {e}"))?;
    restore_snapshot(&snap)?;
    std::fs::remove_file(&path).map_err(|e| format!("清理代理备份文件失败: {e}"))?;
    Ok(true)
}

#[cfg(not(target_os = "macos"))]
pub fn apply(_port: u16) -> Result<SystemProxySnapshot, String> {
    Err("无感系统代理目前仅在 macOS 上支持".into())
}

#[cfg(not(target_os = "macos"))]
pub fn restore_backup_if_present() -> Result<bool, String> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_serde_and_entry_defaults() {
        let s = SystemProxySnapshot {
            service: "Wi-Fi".into(),
            http: ProxyEntryState { enabled: false, server: "127.0.0.1".into(), port: 7890 },
            https: ProxyEntryState::default(),
            socks: ProxyEntryState { enabled: true, server: "192.0.2.1".into(), port: 1080 },
            bypass: vec!["127.0.0.1".into(), "localhost".into(), "*.local".into()],
        };
        let j = serde_json::to_string(&s).unwrap();
        let back: SystemProxySnapshot = serde_json::from_str(&j).unwrap();
        assert_eq!(s, back);
        assert!(!ProxyEntryState::default().enabled);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod live_tests {
    use super::*;

    #[test]
    #[ignore = "modifies real macOS system proxy briefly; run manually"]
    fn manual_apply_and_restore_roundtrip() {
        let fs = native_read::find_service(None).expect("detect active network service");
        let svc = fs.name.clone();
        let before = native_read::read_snapshot(&fs).expect("read before snapshot");

        let applied = apply(18998).expect("apply system proxy");
        assert_eq!(applied.service, svc);
        assert!(backup_path().unwrap().exists());

        let after_apply = native_read::find_service(Some(&svc)).and_then(|f| native_read::read_snapshot(&f)).unwrap();
        assert!(after_apply.http.enabled && after_apply.http.server == "127.0.0.1" && after_apply.http.port == 18998);
        assert!(after_apply.https.enabled && after_apply.https.port == 18998);
        assert!(after_apply.socks.enabled && after_apply.socks.port == 18998);
        assert!(after_apply.bypass.contains(&"127.0.0.1".to_string()));

        // 二次 apply 不得覆盖原始备份
        let _ = apply(18997).expect("second apply keeps original backup");
        let mid = native_read::find_service(Some(&svc)).and_then(|f| native_read::read_snapshot(&f)).unwrap();
        assert_eq!(mid.http.port, 18997);

        assert!(restore_backup_if_present().unwrap());
        assert!(!backup_path().unwrap().exists());

        let after = native_read::find_service(Some(&svc)).and_then(|f| native_read::read_snapshot(&f)).unwrap();
        assert_eq!(before, after, "system proxy state must be restored EXACTLY to pre-test state");
        assert!(!restore_backup_if_present().unwrap());
    }
}
