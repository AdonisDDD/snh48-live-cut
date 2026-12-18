//! 离线准备成员名册并检查本机配置。有效期由实际的清单与 B 站只读查询确认。
use super::*;

pub fn databases(root: &Path) -> Result<()> {
    let mut db = designs::open(root)?;
    if root.join("data/members.sqlite3").try_exists()?
        || root.join("live/resources/members.json").try_exists()?
    {
        let roster = members::local(root)?;
        profile::seed_designs(root, &roster, &mut db)?;
        println!("成员名册已就绪");
    } else {
        println!("成员名册待导入，请按名册指南执行 members init");
    }
    profile::colors(root)?;
    recordings::open(root)?;
    println!("配色、成员创意、录播与处理进度库已就绪");
    Ok(())
}

pub fn check(root: &Path) -> Result<()> {
    databases(root)?;
    let home = env::home_dir().context("无法确定主目录")?;
    let scripts = root.join("tools/bilibili");
    let required = [
        ("直播 Token", root.join("Config/livetoken.config")),
        ("本地成员库", root.join("data/members.sqlite3")),
        ("B 站登录文件", home.join(".config/IdolCut/cookies.json")),
        ("合集工具", root.join(".tools/biliup")),
        ("投稿工具", root.join(".tools/single_zone")),
        ("投稿脚本", scripts.join("bili_submit.py")),
        ("分区回查脚本", scripts.join("bili_check_zone.py")),
        ("转录模型", root.join(".tmp/model.int8.onnx")),
        ("词表", root.join(".tmp/tokens.txt")),
    ];
    let mut ready = !include_str!("replay.rs").contains("IDOLCUT_REPLAY_NOT_CONFIGURED");
    if !ready {
        println!("尚未接入回放，见技能 references/replay.md");
    }
    for (name, path) in required {
        let ok = path
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.len() > 0);
        println!("{name}  {}", if ok { "已找到" } else { "缺失或为空" });
        ready &= ok;
    }
    match profile::current(root) {
        Ok(member) => {
            if profile::palette(root, &member)?.is_some() {
                println!("当前成员及应援色已设置");
            } else {
                println!("待确认当前成员的应援色");
                ready = false;
            }
        }
        Err(_) => {
            println!("待核对首位成员和应援色，可先提供姓名和色号");
            ready = false;
        }
    }
    let defaults = Command::new("python3")
        .current_dir(root)
        .args(["-B", "submit.py", "--check-config"])
        .stdin(Stdio::null())
        .status();
    if !defaults.is_ok_and(|status| status.success()) {
        println!("待核实投稿配置，请检查项目入口和上述提示");
        ready = false;
    }
    println!("已检查本地设置，未验证账号或凭据有效期，未执行投稿。");
    ensure!(ready, "请按初始化说明补齐缺项");
    Ok(())
}
