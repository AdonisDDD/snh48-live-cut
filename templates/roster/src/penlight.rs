// 名册与制作入口只按同一份色卡的主色值精确查找。
pub fn swatches(table: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    table.lines().skip(1).filter_map(|line| {
        let mut fields = line.split(',');
        Some((fields.next()?, fields.next()?, fields.nth(1)?))
    })
}

pub fn primary_id<'a>(table: &'a str, hex: &str) -> Result<&'a str, &'static str> {
    swatches(table)
        .find(|(_, _, color)| *color == hex)
        .map(|(id, _, _)| id)
        .ok_or("需重新点选应援色")
}
