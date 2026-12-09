//! bhyve — FreeBSD hypervisor model: device-string parsing, VM launch
//! arguments, and per-VM configuration as used by rc.d/bhyve and
//! `bhyveload`/`grub` loaders.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;

/// `-s slot,device[,args]` — one virtual device slot.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// PCI slot number.
    pub slot: u8,
    /// Device model name.
    pub kind: DeviceKind,
    /// Raw trailing args (comma-split preserved).
    pub args: Vec<String>,
}

/// Known bhyve device models.
#[derive(Debug, Clone, PartialEq)]
pub enum DeviceKind {
    Hostbridge,
    VirtioNet,
    VirtioBlk,
    Nvme,
    Ahci,
    Virtio9p,
    VirtioFs,
    VirtioScsi,
    VirtioRng,
    VirtioBalloon,
    VirtioInput,
    Passthru,
    Tap,
    Ufb,
    IntelGvt,
    Xhci,
    NvmePci,
    VirtioSound,
    VirtioCrypto,
    VirtioMem,
    VirtioVsock,
    VirtioGpu,
    VirtioDrm,
    Unknown(String),
}

impl DeviceKind {
    /// Parse the device-name token (before args).
    pub fn parse(s: &str) -> Self {
        match s {
            "hostbridge" => Self::Hostbridge,
            "virtio-net" => Self::VirtioNet,
            "virtio-blk" => Self::VirtioBlk,
            "nvme" | "nvme-pci" => Self::Nvme,
            "ahci" => Self::Ahci,
            "virtio-9p" => Self::Virtio9p,
            "virtio-fs" => Self::VirtioFs,
            "virtio-scsi" => Self::VirtioScsi,
            "virtio-rng" => Self::VirtioRng,
            "virtio-balloon" => Self::VirtioBalloon,
            "virtio-input" => Self::VirtioInput,
            "passthru" => Self::Passthru,
            "tap" => Self::Tap,
            "ufb" => Self::Ufb,
            "intel-gvt" => Self::IntelGvt,
            "xhci" => Self::Xhci,
            "virtio-sound" => Self::VirtioSound,
            "virtio-crypto" => Self::VirtioCrypto,
            "virtio-mem" => Self::VirtioMem,
            "virtio-vsock" => Self::VirtioVsock,
            "virtio-gpu" => Self::VirtioGpu,
            "virtio-drm" => Self::VirtioDrm,
            other => Self::Unknown(other.to_string()),
        }
    }

    /// Device kinds that consume a backend resource path/iface in args.
    pub fn is_storage(&self) -> bool {
        matches!(
            self,
            Self::VirtioBlk | Self::Nvme | Self::Ahci | Self::VirtioScsi | Self::Virtio9p
        )
    }

    pub fn is_net(&self) -> bool {
        matches!(self, Self::VirtioNet | Self::Tap)
    }
}

impl Device {
    /// Parse `slot,device[,arg1,arg2,...]`.
    pub fn parse(spec: &str) -> Option<Self> {
        let mut it = spec.split(',');
        let slot: u8 = it.next()?.trim().parse().ok()?;
        let kind = DeviceKind::parse(it.next()?.trim());
        let args = it
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        Some(Self { slot, kind, args })
    }
}

/// Console specification `-l com1,stdio` / `-l hda,files:...`.
#[derive(Debug, Clone, PartialEq)]
pub struct Console {
    pub device: String,
    pub backend: String,
    /// Extra backend args.
    pub args: Vec<String>,
}

impl Console {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut it = spec.split(',');
        let device = it.next()?.trim().to_string();
        let backend = it.next()?.trim().to_string();
        let args = it.map(|s| s.to_string()).collect();
        Some(Self {
            device,
            backend,
            args,
        })
    }
}

/// Memory size like `4G`, `1024M`, `512` (MB).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MemSize(pub u64);

impl MemSize {
    /// Parse `4G`/`4096M`/`4096`/`0` — returns bytes; plain number is MB.
    pub fn parse(s: &str) -> Option<u64> {
        let s = s.trim();
        let (num, mult) = if let Some(n) = s.strip_suffix('G') {
            (n, 1024 * 1024 * 1024u64)
        } else if let Some(n) = s.strip_suffix('M') {
            (n, 1024 * 1024)
        } else if let Some(n) = s.strip_suffix('K') {
            (n, 1024)
        } else {
            (s, 1024 * 1024) // bare number = MB per bhyve
        };
        num.trim()
            .parse::<f64>()
            .ok()
            .map(|v| (v * mult as f64) as u64)
    }
}

/// A whole VM invocation modelled on `bhyve` flags.
#[derive(Debug, Clone, Default)]
pub struct VmSpec {
    /// VM name (final argv positional).
    pub name: Option<String>,
    /// -c vCPU count.
    pub vcpus: Option<u32>,
    /// -m memory (bytes).
    pub mem: Option<u64>,
    /// -H hostbase for GDB stub.
    pub gdb: Option<String>,
    /// -P gdb port.
    pub gdb_port: Option<u16>,
    /// -k kernel path (bhyveload/grub).
    pub kernel: Option<String>,
    /// -u utun/uefi vars path.
    pub uefi_vars: Option<String>,
    /// -e var=value firmware vars.
    pub fw_vars: Vec<String>,
    /// -l console specs.
    pub consoles: Vec<Console>,
    /// -s device slots.
    pub devices: Vec<Device>,
    /// -r VM name alias.
    pub run_name: Option<String>,
    /// -S (single-shot, exit after boot).
    pub single_shot: bool,
    /// -B guest ACPI? debug flags kept raw.
    pub extra: Vec<String>,
}

impl VmSpec {
    /// Parse a `bhyve` command line (argv after `bhyve`).
    pub fn parse_args(args: &[String]) -> Self {
        let mut v = VmSpec::default();
        let mut i = 0;
        while i < args.len() {
            let a = &args[i];
            match a.as_str() {
                "-c" => {
                    if let Some(x) = args.get(i + 1) {
                        v.vcpus = x.parse().ok();
                        i += 1;
                    }
                }
                "-m" => {
                    if let Some(x) = args.get(i + 1) {
                        v.mem = MemSize::parse(x);
                        i += 1;
                    }
                }
                "-H" => {
                    if let Some(x) = args.get(i + 1) {
                        v.gdb = Some(x.clone());
                        i += 1;
                    }
                }
                "-P" => {
                    if let Some(x) = args.get(i + 1) {
                        v.gdb_port = x.parse().ok();
                        i += 1;
                    }
                }
                "-k" => {
                    if let Some(x) = args.get(i + 1) {
                        v.kernel = Some(x.clone());
                        i += 1;
                    }
                }
                "-u" => {
                    if let Some(x) = args.get(i + 1) {
                        v.uefi_vars = Some(x.clone());
                        i += 1;
                    }
                }
                "-e" => {
                    if let Some(x) = args.get(i + 1) {
                        v.fw_vars.push(x.clone());
                        i += 1;
                    }
                }
                "-l" => {
                    if let Some(x) = args.get(i + 1) {
                        if let Some(c) = Console::parse(x) {
                            v.consoles.push(c);
                        }
                        i += 1;
                    }
                }
                "-s" => {
                    if let Some(x) = args.get(i + 1) {
                        if let Some(d) = Device::parse(x) {
                            v.devices.push(d);
                        }
                        i += 1;
                    }
                }
                "-r" => {
                    if let Some(x) = args.get(i + 1) {
                        v.run_name = Some(x.clone());
                        i += 1;
                    }
                }
                "-S" => v.single_shot = true,
                _ => {
                    if !a.starts_with('-') {
                        v.name = Some(a.clone());
                    } else {
                        v.extra.push(a.clone());
                    }
                }
            }
            i += 1;
        }
        v
    }

    /// Render back to a `bhyve` argv vector (excluding binary name).
    pub fn to_args(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(c) = self.vcpus {
            out.push("-c".into());
            out.push(c.to_string());
        }
        if let Some(m) = self.mem {
            out.push("-m".into());
            out.push(format!("{}M", m / (1024 * 1024)));
        }
        if let Some(g) = &self.gdb {
            out.push("-H".into());
            out.push(g.clone());
        }
        if let Some(p) = self.gdb_port {
            out.push("-P".into());
            out.push(p.to_string());
        }
        if let Some(k) = &self.kernel {
            out.push("-k".into());
            out.push(k.clone());
        }
        if let Some(u) = &self.uefi_vars {
            out.push("-u".into());
            out.push(u.clone());
        }
        for e in &self.fw_vars {
            out.push("-e".into());
            out.push(e.clone());
        }
        for c in &self.consoles {
            out.push("-l".into());
            out.push(format!("{},{}", c.device, c.backend));
        }
        for d in &self.devices {
            out.push("-s".into());
            let mut s = format!("{},{}", d.slot, device_kind_name(&d.kind));
            for a in &d.args {
                s.push(',');
                s.push_str(a);
            }
            out.push(s);
        }
        if let Some(r) = &self.run_name {
            out.push("-r".into());
            out.push(r.clone());
        }
        if self.single_shot {
            out.push("-S".into());
        }
        out.extend(self.extra.iter().cloned());
        if let Some(n) = &self.name {
            out.push(n.clone());
        }
        out
    }
}

fn device_kind_name(k: &DeviceKind) -> String {
    match k {
        DeviceKind::Hostbridge => "hostbridge",
        DeviceKind::VirtioNet => "virtio-net",
        DeviceKind::VirtioBlk => "virtio-blk",
        DeviceKind::Nvme | DeviceKind::NvmePci => "nvme",
        DeviceKind::Ahci => "ahci",
        DeviceKind::Virtio9p => "virtio-9p",
        DeviceKind::VirtioFs => "virtio-fs",
        DeviceKind::VirtioScsi => "virtio-scsi",
        DeviceKind::VirtioRng => "virtio-rng",
        DeviceKind::VirtioBalloon => "virtio-balloon",
        DeviceKind::VirtioInput => "virtio-input",
        DeviceKind::Passthru => "passthru",
        DeviceKind::Tap => "tap",
        DeviceKind::Ufb => "ufb",
        DeviceKind::IntelGvt => "intel-gvt",
        DeviceKind::Xhci => "xhci",
        DeviceKind::VirtioSound => "virtio-sound",
        DeviceKind::VirtioCrypto => "virtio-crypto",
        DeviceKind::VirtioMem => "virtio-mem",
        DeviceKind::VirtioVsock => "virtio-vsock",
        DeviceKind::VirtioGpu => "virtio-gpu",
        DeviceKind::VirtioDrm => "virtio-drm",
        DeviceKind::Unknown(s) => return s.clone(),
    }
    .to_string()
}

/// Validation issues for a VM spec.
#[derive(Debug, Clone, PartialEq)]
pub enum BhvIssue {
    /// Duplicate PCI slot.
    DupSlot(u8),
    /// Storage device with no backend arg.
    StorageMissingBackend { slot: u8 },
    /// Net device with no iface arg.
    NetMissingIface { slot: u8 },
    /// No boot path (kernel+loader or bootrom device).
    NoBootDevice,
    /// Memory or vCPU zero/absent.
    MissingResources,
    /// Unknown device kind.
    UnknownDevice { slot: u8, kind: String },
}

/// Static validation of a VM spec.
pub fn validate(v: &VmSpec) -> Vec<BhvIssue> {
    let mut issues = Vec::new();
    let mut slots = std::collections::BTreeSet::new();
    for d in &v.devices {
        if !slots.insert(d.slot) {
            issues.push(BhvIssue::DupSlot(d.slot));
        }
        if let DeviceKind::Unknown(k) = &d.kind {
            issues.push(BhvIssue::UnknownDevice {
                slot: d.slot,
                kind: k.clone(),
            });
        }
        if d.kind.is_storage() && d.args.is_empty() {
            issues.push(BhvIssue::StorageMissingBackend { slot: d.slot });
        }
        if d.kind.is_net() && d.args.is_empty() {
            issues.push(BhvIssue::NetMissingIface { slot: d.slot });
        }
    }
    if v.vcpus.is_none() || v.mem.is_none() {
        issues.push(BhvIssue::MissingResources);
    }
    // boot device: kernel arg, or a storage device present
    let has_boot = v.kernel.is_some() || v.devices.iter().any(|d| d.kind.is_storage());
    if !has_boot {
        issues.push(BhvIssue::NoBootDevice);
    }
    issues
}

/// rc.conf-style `bhyve_<name>_*` settings for the rc.d script.
#[derive(Debug, Clone, Default)]
pub struct RcConf {
    /// `bhyve_<name>_config` — device string args.
    pub config: String,
    /// `bhyve_<name>_flags` — extra flags.
    pub flags: String,
    /// `bhyve_<name>_run` — yes/no.
    pub run: bool,
}

/// Parse `bhyve_<name>_config="-c 2 -m 1G ..."` style lines.
pub fn parse_rc_conf(text: &str) -> BTreeMap<String, RcConf> {
    let mut map: BTreeMap<String, RcConf> = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        let key = line[..eq].trim();
        let mut val = line[eq + 1..].trim().to_string();
        if val.len() >= 2 && val.starts_with('"') && val.ends_with('"') {
            val = val[1..val.len() - 1].to_string();
        }
        let Some(rest) = key.strip_prefix("bhyve_") else {
            continue;
        };
        let Some((name, field)) = rest.rsplit_once('_') else {
            continue;
        };
        let e = map.entry(name.to_string()).or_default();
        match field {
            "config" => e.config = val,
            "flags" => e.flags = val,
            "run" => e.run = matches!(val.to_lowercase().as_str(), "yes" | "true" | "1" | "on"),
            _ => {}
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_parse() {
        let d = Device::parse("1,virtio-blk,/dev/vda,ro").unwrap();
        assert_eq!(d.slot, 1);
        assert_eq!(d.kind, DeviceKind::VirtioBlk);
        assert_eq!(d.args, vec!["/dev/vda".to_string(), "ro".to_string()]);
        assert!(Device::parse("x,foo").is_none());
    }

    #[test]
    fn mem_sizes() {
        assert_eq!(MemSize::parse("4G"), Some(4 * 1024 * 1024 * 1024));
        assert_eq!(MemSize::parse("1024M"), Some(1024 * 1024 * 1024));
        assert_eq!(MemSize::parse("512"), Some(512 * 1024 * 1024)); // bare = MB
        assert_eq!(MemSize::parse("bogus"), None);
    }

    #[test]
    fn parse_args_roundtrip() {
        let argv: Vec<String> = [
            "-c",
            "4",
            "-m",
            "4G",
            "-l",
            "com1,stdio",
            "-s",
            "0,hostbridge",
            "-s",
            "1,virtio-net,tap0",
            "-s",
            "2,nvme,/data/disk.img",
            "testvm",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let v = VmSpec::parse_args(&argv);
        assert_eq!(v.vcpus, Some(4));
        assert_eq!(v.mem, Some(4 * 1024 * 1024 * 1024));
        assert_eq!(v.name.as_deref(), Some("testvm"));
        assert_eq!(v.devices.len(), 3);
        let out = v.to_args();
        assert!(out.windows(2).any(|w| w == ["-c", "4"]));
        assert!(out.contains(&"testvm".to_string()));
    }

    #[test]
    fn validates() {
        let good = VmSpec::parse_args(&[
            "-c".into(),
            "2".into(),
            "-m".into(),
            "1G".into(),
            "-s".into(),
            "0,hostbridge".into(),
            "-s".into(),
            "1,virtio-blk,/d.img".into(),
            "vm".into(),
        ]);
        assert!(validate(&good).is_empty());

        let bad = VmSpec::parse_args(&[
            "-s".into(),
            "0,hostbridge".into(),
            "-s".into(),
            "0,bogus-dev".into(),
        ]);
        let issues = validate(&bad);
        assert!(issues.contains(&BhvIssue::DupSlot(0)));
        assert!(issues.contains(&BhvIssue::MissingResources));
        assert!(issues.contains(&BhvIssue::NoBootDevice));
        assert!(issues
            .iter()
            .any(|i| matches!(i, BhvIssue::UnknownDevice { kind, .. } if kind == "bogus-dev")));
    }

    #[test]
    fn rc_conf_parse() {
        let text = "\
bhyve_linux_config=\"-c 2 -m 2G -l com1,stdio -s 0,hostbridge -s 1,nvme,/vm/disk.img\"
bhyve_linux_flags=\"-S\"
bhyve_linux_run=\"yes\"
bhyve_other_config=\"-c 1 -m 512M\"
";
        let m = parse_rc_conf(text);
        assert!(m["linux"].run);
        assert!(m["linux"].config.starts_with("-c 2"));
        assert!(m["linux"].config.contains("nvme,/vm/disk.img"));
        assert!(!m["other"].run);
    }
}
