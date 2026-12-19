// 名册与制作入口只按同一份色卡的主色值精确查找。
pub fn swatches(table: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    table.lines().skip(1).filter_map(|line| {
        let mut fields = line.split(',');
        Some((fields.next()?, fields.next()?, fields.nth(1)?))
    })
}

pub fn primary_id<'a>(table: &'a str, hex: &str) -> Result<&'a str, &'static str> {
    let rows = swatches(table).collect::<Vec<_>>();
    super::domain::unique_match(&rows.iter().map(|v| v.2 == hex).collect::<Vec<_>>())
        .map(|i| rows[i])
        .map(|(id, _, _)| id)
        .ok_or("需重新点选应援色")
}

pub fn selection(codes: &[String]) -> Option<Vec<(&'static str, &'static str, &'static str)>> {
    let rows = swatches(super::PALETTE).collect::<Vec<_>>();
    let order = codes
        .iter()
        .map(|code| {
            super::domain::unique_match(&rows.iter().map(|v| v.0 == code).collect::<Vec<_>>())
        })
        .collect::<Option<Vec<_>>>()?;
    super::domain::palette_valid(&order).then(|| order.into_iter().map(|i| rows[i]).collect())
}

pub fn ordered(
    db: &rusqlite::Connection,
    member: i64,
    hex: &str,
) -> rusqlite::Result<Result<Vec<(&'static str, &'static str, &'static str)>, &'static str>> {
    use rusqlite::OptionalExtension;
    let Ok(id) = primary_id(super::PALETTE, hex) else {
        return Ok(Err("需重新点选应援色"));
    };
    let exists = db
        .prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='palette_order'")?
        .exists([])?;
    let raw = if exists {
        db.query_row(
            "SELECT CAST(codes AS BLOB) FROM palette_order WHERE member_id=?",
            [member],
            |r| r.get::<_, Option<Vec<u8>>>(0),
        )
        .optional()?
    } else {
        None
    };
    let codes = match raw {
        Some(bytes) => bytes.and_then(|v| serde_json::from_slice::<Vec<String>>(&v).ok()),
        None => Some(vec![id.to_owned()]),
    };
    Ok(codes
        .and_then(|s| selection(&s))
        .filter(|v| v[0].0 == id)
        .ok_or("配色顺序无效，请重新点选应援色"))
}
