use windows::core::{HSTRING, Interface};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

pub const UPDATE_ACTION_URI: &str = "xbattery-action://update-now";
pub const DISMISS_ACTION_URI: &str = "xbattery-action://dismiss-update";
pub const FEEDBACK_ACTION_PREFIX: &str = "xbattery-action://feedback/";

pub fn feedback_action_uri(number: u64) -> String {
    format!("{FEEDBACK_ACTION_PREFIX}{number}")
}

pub fn supported() -> bool {
    crate::autostart::is_packaged()
}

fn escape_xml(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&apos;"),
            _ => output.push(character),
        }
    }
    output
}

fn toast_xml(device_name: &str, level: u8, threshold: u8) -> String {
    let name = escape_xml(device_name);
    if crate::i18n::english() {
        format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>Low battery</text><text>{name} is at {level}%, below the {threshold}% threshold. Please charge it soon.</text></binding></visual><audio silent=\"false\"/></toast>"
        )
    } else {
        format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>低电量提醒</text><text>{name} 电量仅剩 {level}%，已低于 {threshold}%，请及时充电。</text></binding></visual><audio silent=\"false\"/></toast>"
        )
    }
}

fn full_toast_xml(device_name: &str) -> String {
    let name = escape_xml(device_name);
    if crate::i18n::english() {
        format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>Battery full</text><text>{name} is fully charged (100%). You can unplug it now.</text></binding></visual><audio silent=\"false\"/></toast>"
        )
    } else {
        format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>充满电提醒</text><text>{name} 已充满（100%），可以拔掉充电线了。</text></binding></visual><audio silent=\"false\"/></toast>"
        )
    }
}

fn update_toast_xml() -> &'static str {
    if crate::i18n::english() {
        "<toast><visual><binding template=\"ToastGeneric\"><text>Update available</text><text>A new version of X-Battery is available in Microsoft Store. Update quietly in the background.</text></binding></visual><actions><action content=\"Update now\" arguments=\"xbattery-action://update-now\" activationType=\"protocol\"/><action content=\"Later\" arguments=\"xbattery-action://dismiss-update\" activationType=\"protocol\"/></actions><audio silent=\"true\"/></toast>"
    } else {
        "<toast><visual><binding template=\"ToastGeneric\"><text>发现新版本</text><text>X-Battery 在微软商店有可用更新，可直接在后台静默更新。</text></binding></visual><actions><action content=\"立即更新\" arguments=\"xbattery-action://update-now\" activationType=\"protocol\"/><action content=\"稍后\" arguments=\"xbattery-action://dismiss-update\" activationType=\"protocol\"/></actions><audio silent=\"true\"/></toast>"
    }
}

fn mandatory_update_toast_xml() -> &'static str {
    if crate::i18n::english() {
        "<toast><visual><binding template=\"ToastGeneric\"><text>Important update available</text><text>An important fix for X-Battery is ready in Microsoft Store. Update now to stay protected.</text></binding></visual><actions><action content=\"Update now\" arguments=\"xbattery-action://update-now\" activationType=\"protocol\"/></actions><audio silent=\"false\"/></toast>"
    } else {
        "<toast><visual><binding template=\"ToastGeneric\"><text>发现重要修复更新</text><text>X-Battery 在微软商店发布了重要修复更新，建议立即更新。</text></binding></visual><actions><action content=\"立即更新\" arguments=\"xbattery-action://update-now\" activationType=\"protocol\"/></actions><audio silent=\"false\"/></toast>"
    }
}

fn feedback_reply_toast_xml(number: u64, device_name: &str) -> String {
    let name = escape_xml(device_name);
    let uri = feedback_action_uri(number);
    if crate::i18n::english() {
        format!(
            "<toast launch=\"{uri}\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>New reply to your feedback</text><text>The developer replied to your feedback for {name} (#{number}).</text></binding></visual><actions><action content=\"View reply\" arguments=\"{uri}\" activationType=\"protocol\"/></actions><audio silent=\"false\"/></toast>"
        )
    } else {
        format!(
            "<toast launch=\"{uri}\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>反馈收到开发者回复</text><text>你提交的「{name}」(#{number}) 收到了新回复，点击查看详情。</text></binding></visual><actions><action content=\"查看回复\" arguments=\"{uri}\" activationType=\"protocol\"/></actions><audio silent=\"false\"/></toast>"
        )
    }
}

fn notification(device_key: &str, device_name: &str, level: u8, threshold: u8) -> windows::core::Result<ToastNotification> {
    let document: XmlDocument = unsafe {
        windows::Win32::System::WinRT::RoActivateInstance(&HSTRING::from("Windows.Data.Xml.Dom.XmlDocument"))
    }?.cast()?;
    document.LoadXml(&HSTRING::from(toast_xml(device_name, level, threshold)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    let tag: String = device_key.chars().take(16).collect();
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from("battery-low"))?;
    Ok(toast)
}

fn full_notification(device_key: &str, device_name: &str) -> windows::core::Result<ToastNotification> {
    let document: XmlDocument = unsafe {
        windows::Win32::System::WinRT::RoActivateInstance(&HSTRING::from("Windows.Data.Xml.Dom.XmlDocument"))
    }?.cast()?;
    document.LoadXml(&HSTRING::from(full_toast_xml(device_name)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    let tag: String = device_key.chars().take(16).collect();
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from("battery-full"))?;
    Ok(toast)
}

fn update_notification(mandatory: bool) -> windows::core::Result<ToastNotification> {
    let document: XmlDocument = unsafe {
        windows::Win32::System::WinRT::RoActivateInstance(&HSTRING::from("Windows.Data.Xml.Dom.XmlDocument"))
    }?.cast()?;
    let xml = if mandatory {
        mandatory_update_toast_xml()
    } else {
        update_toast_xml()
    };
    document.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&HSTRING::from("store-update"))?;
    toast.SetGroup(&HSTRING::from("app-update"))?;
    Ok(toast)
}

fn feedback_reply_notification(number: u64, device_name: &str) -> windows::core::Result<ToastNotification> {
    let document: XmlDocument = unsafe {
        windows::Win32::System::WinRT::RoActivateInstance(&HSTRING::from("Windows.Data.Xml.Dom.XmlDocument"))
    }?.cast()?;
    document.LoadXml(&HSTRING::from(feedback_reply_toast_xml(number, device_name)))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    let tag: String = format!("fb-{number}").chars().take(16).collect();
    toast.SetTag(&HSTRING::from(tag))?;
    toast.SetGroup(&HSTRING::from("feedback-reply"))?;
    Ok(toast)
}

pub fn show_low_battery(device_key: &str, device_name: &str, level: u8, threshold: u8) -> Result<(), String> {
    if !supported() {
        return Err("当前非微软商店版，暂不支持触发 Windows 低电量系统通知".into());
    }
    let _apartment = crate::winrt::Apartment::open()?;
    let result = (|| -> windows::core::Result<()> {
        let toast = notification(device_key, device_name, level, threshold)?;
        ToastNotificationManager::CreateToastNotifier()?.Show(&toast)
    })();
    result.map_err(|error| format!("显示系统通知失败：0x{:08X}", error.code().0 as u32))
}

pub fn show_full_battery(device_key: &str, device_name: &str) -> Result<(), String> {
    if !supported() {
        return Err("当前非微软商店版，暂不支持触发 Windows 充满电系统通知".into());
    }
    let _apartment = crate::winrt::Apartment::open()?;
    let result = (|| -> windows::core::Result<()> {
        let toast = full_notification(device_key, device_name)?;
        ToastNotificationManager::CreateToastNotifier()?.Show(&toast)
    })();
    result.map_err(|error| format!("显示系统通知失败：0x{:08X}", error.code().0 as u32))
}

/// 检测到微软商店有新版本时发送系统 Toast 通知（静音不打扰，点击自动唤起主窗口）。
pub fn show_update_available() -> Result<(), String> {
    if !supported() {
        return Err("当前非微软商店版，暂不支持触发 Windows 更新系统通知".into());
    }
    let _apartment = crate::winrt::Apartment::open()?;
    let result = (|| -> windows::core::Result<()> {
        let toast = update_notification(false)?;
        ToastNotificationManager::CreateToastNotifier()?.Show(&toast)
    })();
    result.map_err(|error| format!("显示系统通知失败：0x{:08X}", error.code().0 as u32))
}

/// 检测到微软商店重要强制更新且当前无法静默安装时发送系统 Toast 通知。
pub fn show_mandatory_update_available() -> Result<(), String> {
    if !supported() {
        return Err("当前非微软商店版，暂不支持触发 Windows 更新系统通知".into());
    }
    let _apartment = crate::winrt::Apartment::open()?;
    let result = (|| -> windows::core::Result<()> {
        let toast = update_notification(true)?;
        ToastNotificationManager::CreateToastNotifier()?.Show(&toast)
    })();
    result.map_err(|error| format!("显示系统通知失败：0x{:08X}", error.code().0 as u32))
}

/// 检测到用户提交的反馈收到开发者新回复时发送系统 Toast 通知，点击可直达对应反馈详情页。
pub fn show_feedback_reply(number: u64, device_name: &str) -> Result<(), String> {
    if !supported() {
        return Err("当前非微软商店版，暂不支持触发 Windows 反馈回复系统通知".into());
    }
    let _apartment = crate::winrt::Apartment::open()?;
    let result = (|| -> windows::core::Result<()> {
        let toast = feedback_reply_notification(number, device_name)?;
        ToastNotificationManager::CreateToastNotifier()?.Show(&toast)
    })();
    result.map_err(|error| format!("显示系统通知失败：0x{:08X}", error.code().0 as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_document_escapes_device_names_and_retains_notification_identity() {
        std::thread::spawn(|| {
            let _apartment = crate::winrt::Apartment::open().unwrap();
            let toast = notification("0123456789abcdefghijkl", "A<&\"'测试", 9, 20).unwrap();
            assert_eq!(toast.Tag().unwrap().to_string_lossy(), "0123456789abcdef");
            assert_eq!(toast.Group().unwrap().to_string_lossy(), "battery-low");
            let xml = toast.Content().unwrap().GetXml().unwrap().to_string_lossy();
            assert!(xml.contains("&lt;"));
            assert!(xml.contains("&amp;"));
            assert!(xml.contains("9"));
            assert!(xml.contains("20"));
        }).join().unwrap();
    }

    #[test]
    fn document_failure_releases_the_apartment_before_the_next_notification() {
        std::thread::spawn(|| {
            {
                let _apartment = crate::winrt::Apartment::open().unwrap();
                assert!(notification("key", "invalid\u{0}name", 9, 20).is_err());
            }
            let _apartment = crate::winrt::Apartment::open().unwrap();
            assert!(notification("key", "valid", 9, 20).is_ok());
            let full = full_notification("0123456789abcdefghijkl", "A<&\"'测试").unwrap();
            assert_eq!(full.Tag().unwrap().to_string_lossy(), "0123456789abcdef");
            assert_eq!(full.Group().unwrap().to_string_lossy(), "battery-full");
            let full_xml = full.Content().unwrap().GetXml().unwrap().to_string_lossy();
            assert!(full_xml.contains("&lt;"));
            assert!(full_xml.contains("100%"));
            let update = update_notification(false).unwrap();
            assert_eq!(update.Tag().unwrap().to_string_lossy(), "store-update");
            assert_eq!(update.Group().unwrap().to_string_lossy(), "app-update");
            let update_xml = update.Content().unwrap().GetXml().unwrap().to_string_lossy();
            assert!(update_xml.contains("X-Battery"));
            assert!(update_xml.contains(UPDATE_ACTION_URI));
            assert!(update_xml.contains(DISMISS_ACTION_URI));
            let mandatory = update_notification(true).unwrap();
            let mandatory_xml = mandatory.Content().unwrap().GetXml().unwrap().to_string_lossy();
            assert!(mandatory_xml.contains("X-Battery"));
            assert!(mandatory_xml.contains(UPDATE_ACTION_URI));
            assert!(!mandatory_xml.contains(DISMISS_ACTION_URI));
            let fb = feedback_reply_notification(18, "DAREU <&> AE6").unwrap();
            assert_eq!(fb.Tag().unwrap().to_string_lossy(), "fb-18");
            assert_eq!(fb.Group().unwrap().to_string_lossy(), "feedback-reply");
            let fb_xml = fb.Content().unwrap().GetXml().unwrap().to_string_lossy();
            assert!(fb_xml.contains("&lt;&amp;&gt;"));
            assert!(fb_xml.contains("#18"));
            assert!(fb_xml.contains("xbattery-action://feedback/18"));
        }).join().unwrap();
    }
}
