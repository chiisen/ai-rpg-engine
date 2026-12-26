//! 四分之一格自動接邊：把一格切成四塊，每塊依相鄰三格（橫、直、斜）是不是同種，
//! 從接邊圖集挑出對應的四分之一。播放器與地圖預覽共用。
//!
//! 圖集是 3×6 格（每格一個 tile）：上半 3×3 是「島」（中間是這種地、四周是別的），
//! 下半 3×3 是「洞」（四周是這種地、中間挖空），只取它四個角落的凹角。

/// 四塊（左上、右上、左下、右下）各自在圖集裡的位置，以四分之一格為單位（x 0～5、y 0～11）。
/// `same(dx, dy)`：那個方向的鄰格是不是同種（地圖外當作同種）。
/// 四周都同種時回傳 None（直接畫整格原圖就好）。
pub fn quarters(same: impl Fn(i32, i32) -> bool) -> Option<[(u32, u32); 4]> {
    let mut out = [(0, 0); 4];
    let mut plain = true;
    for (i, (qx, qy)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
        let dx = if qx == 0 { -1 } else { 1 };
        let dy = if qy == 0 { -1 } else { 1 };
        let (h, v, d) = (same(dx, 0), same(0, dy), same(dx, dy));
        let (tx, ty) = match (h, v) {
            (false, false) => (2 * qx, 2 * qy),
            (false, true) => (2 * qx, 1),
            (true, false) => (1, 2 * qy),
            (true, true) if d => (1, 1),
            // 凹角：用「洞」那塊對角的格子
            (true, true) => (2 - 2 * qx, 3 + 2 - 2 * qy),
        };
        if (tx, ty) != (1, 1) {
            plain = false;
        }
        out[i] = (tx * 2 + qx, ty * 2 + qy);
    }
    (!plain).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_same_is_plain() {
        assert!(quarters(|_, _| true).is_none());
    }

    #[test]
    fn lone_tile_uses_island_corners() {
        let q = quarters(|_, _| false).unwrap();
        assert_eq!(q, [(0, 0), (5, 0), (0, 5), (5, 5)]);
    }

    #[test]
    fn inner_corner_uses_hole() {
        // 只有左上斜角不同：左上那塊是凹角，取洞的右下格（2, 5）的左上四分之一
        let q = quarters(|dx, dy| !(dx == -1 && dy == -1)).unwrap();
        assert_eq!(q[0], (4, 10));
        assert_eq!(q[1], (3, 2), "其他三塊是中間");
    }

    #[test]
    fn top_edge() {
        let q = quarters(|_, dy| dy != -1).unwrap();
        assert_eq!(q[0], (2, 0));
        assert_eq!(q[1], (3, 0));
        assert_eq!(q[2], (2, 3));
    }
}
