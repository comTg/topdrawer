use anyhow::anyhow;
use objc2_foundation::NSBundle;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

use crate::platform::LoginItem;

pub struct MacLoginItem;

impl LoginItem for MacLoginItem {
    fn is_enabled(&self) -> Option<bool> {
        // `cargo run` 出来的不是 `.app`，系统不知道该启动什么。
        NSBundle::mainBundle().bundleIdentifier()?;
        // SAFETY: 只查询状态，没有前提条件。
        let status = unsafe { SMAppService::mainAppService().status() };
        Some(status == SMAppServiceStatus::Enabled)
    }

    fn set_enabled(&self, enabled: bool) -> anyhow::Result<()> {
        // SAFETY: 注册的是本应用自己，没有别的前提条件。
        unsafe {
            let service = SMAppService::mainAppService();
            if enabled {
                service.registerAndReturnError()
            } else {
                service.unregisterAndReturnError()
            }
            .map_err(|error| anyhow!("{}", error.localizedDescription()))?;
            // 用户在系统设置里关过，应用自己打不开，要由用户去那里打开。
            if enabled && service.status() == SMAppServiceStatus::RequiresApproval {
                SMAppService::openSystemSettingsLoginItems();
            }
        }
        Ok(())
    }
}
