//! Fitur ponsel Kopdar: notifikasi bernada, alarm otomasi, layanan latar belakang, dan buka berkas.

use serde::de::DeserializeOwned;
use tauri::{
  plugin::{Builder, PluginHandle, TauriPlugin},
  AppHandle, Manager, Runtime,
};

struct Jembatan<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
  Builder::new("kopdar")
    .setup(|app, api| {
      app.manage(Jembatan(api.register_android_plugin("com.museaikopdar.app", "KopdarPlugin")?));
      Ok(())
    })
    .build()
}

pub async fn panggil<T: DeserializeOwned + Send + 'static>(
  app: &AppHandle,
  perintah: &str,
  isi: serde_json::Value,
) -> Result<T, String> {
  let jembatan = app.state::<Jembatan<tauri::Wry>>();
  jembatan.0.run_mobile_plugin_async(perintah.to_string(), isi).await.map_err(|e| e.to_string())
}
