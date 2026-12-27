# sea-sdk

Write native plugins for [Sea](https://github.com/brilyyy/sea-modloader), a modloader for FL_2027, in Rust.
A plugin is a DLL at `sea/mods/<id>/plugin.dll`.

**A plugin is native code with full access to the game and your computer.** Sea cannot sandbox it.

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
sea-sdk = "0.1"
```

```rust,ignore
use sea_sdk::{Event, Host, Plugin, export_plugin};

struct Hello;

impl Plugin for Hello {
    fn event(&mut self, host: &Host, event: Event<'_>) {
        if let Event::Key("F6") = event {
            host.log("pressed");
        }
    }
}

export_plugin!(|host: &Host| {
    // `None` refuses to load.
    host.bind("F6", true).ok()?;
    Some(Hello)
});
```

The [plugin guide](https://github.com/brilyyy/sea-modloader/blob/main/docs/PLUGINS.md) says how to build and enable
a plugin, and lists the events and services.

`sea-sdk` has the MIT license. When you give a plugin out, add its license text.
