//! 1ノードのパラメータ名を引く索引
//!
//! 上流はキーを1つ読むたびに全パラメータ名と比較するので、1ノードに数千個あると二乗で効いてくる。
//! 少ないうちは比較のほうが速いため、[`THRESHOLD`] 個を超えてから作る。
use core::ffi::{CStr, c_char};
use ros2_abi::rcl_yaml_param_parser::rcl_node_params_t;

const THRESHOLD: usize = 16;

#[derive(Clone, Copy)]
struct Slot {
    hash: u32,
    /// `parameter_names` の添字 + 1。0は空き。
    entry: u32,
}

/// 名前が書き換わった古い項目も残す。引いた後に必ず現在の名前と比べるので害はない。
pub struct NameIndex {
    node_idx: Option<usize>,
    slots: Vec<Slot>,
    used: usize,
}

fn hash(name: &[u8]) -> u32 {
    // FNV-1a
    name.iter().fold(0x811c_9dc5, |hash, &byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

unsafe fn name_at<'a>(node: &'a rcl_node_params_t, index: usize) -> &'a CStr {
    let name = *node.parameter_names.add(index);
    if name.is_null() { c"" } else { CStr::from_ptr(name) }
}

impl NameIndex {
    pub const fn new() -> Self {
        Self { node_idx: None, slots: Vec::new(), used: 0 }
    }

    /// 同じ名前が複数あるときは、上流の前からの探索と同じく一番若い添字を返す。
    pub unsafe fn find(
        &mut self,
        node_idx: usize,
        node: &rcl_node_params_t,
        name: *const c_char,
    ) -> Option<usize> {
        let name = CStr::from_ptr(name);
        if node.num_params <= THRESHOLD
            || (self.node_idx != Some(node_idx) && !self.rebuild(node_idx, node))
        {
            return (0..node.num_params).find(|&index| name_at(node, index) == name);
        }
        let hash = hash(name.to_bytes());
        let mut found: Option<usize> = None;
        for position in self.probe(hash) {
            let Some(slot) = self.slots.get(position).filter(|slot| slot.entry != 0) else {
                break;
            };
            let index = slot.entry as usize - 1;
            if slot.hash == hash
                && found.is_none_or(|best| index < best)
                && name_at(node, index) == name
            {
                found = Some(index);
            }
        }
        found
    }

    /// `index` 番目に名前が付いた、または変わったときに呼ぶ。
    pub unsafe fn insert(&mut self, node_idx: usize, node: &rcl_node_params_t, index: usize) {
        if self.node_idx != Some(node_idx) {
            return;
        }
        if (self.used + 1) * 2 > self.slots.len() {
            self.rebuild(node_idx, node);
            return;
        }
        self.place(name_at(node, index), index);
    }

    fn probe(&self, hash: u32) -> impl Iterator<Item = usize> + use<> {
        let mask = self.slots.len() - 1;
        let start = (hash ^ (hash >> 16)) as usize;
        (0..=mask).map(move |step| start.wrapping_add(step) & mask)
    }

    fn place(&mut self, name: &CStr, index: usize) {
        let hash = hash(name.to_bytes());
        for position in self.probe(hash) {
            if let Some(slot) = self.slots.get_mut(position)
                && slot.entry == 0
            {
                *slot = Slot { hash, entry: index as u32 + 1 };
                self.used += 1;
                return;
            }
        }
    }

    /// 確保できなければ索引なしで続ける。
    unsafe fn rebuild(&mut self, node_idx: usize, node: &rcl_node_params_t) -> bool {
        self.node_idx = None;
        self.used = 0;
        self.slots.clear();
        let len = (node.num_params + 1).saturating_mul(4).next_power_of_two();
        if u32::try_from(node.num_params + 1).is_err() || self.slots.try_reserve_exact(len).is_err()
        {
            return false;
        }
        self.slots.resize(len, Slot { hash: 0, entry: 0 });
        for index in 0..node.num_params {
            self.place(name_at(node, index), index);
        }
        self.node_idx = Some(node_idx);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 追加と改名を繰り返し、前からの探索と常に同じ答えになることを確かめる。
    #[test]
    fn matches_linear_scan() {
        let pool: Vec<_> = (0..60)
            .map(|i| std::ffi::CString::new(format!("group_{}.x{i}", i % 7)).unwrap())
            .collect();
        let mut names: Vec<*mut c_char> = Vec::with_capacity(4096);
        let mut seed = 1u32;
        let mut random = |limit: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize % limit
        };
        let mut index = NameIndex::new();
        for step in 0..4000 {
            let name = pool[random(pool.len())].as_ptr().cast_mut();
            let at = if step % 3 == 0 && !names.is_empty() {
                let at = random(names.len());
                names[at] = name;
                at
            } else {
                names.push(name);
                names.len() - 1
            };
            let node = rcl_node_params_t {
                parameter_names: names.as_mut_ptr(),
                parameter_values: core::ptr::null_mut(),
                num_params: names.len(),
                capacity_params: names.capacity(),
            };
            let wanted = &pool[random(pool.len())];
            unsafe {
                index.insert(0, &node, at);
                let linear = (0..names.len()).find(|&i| name_at(&node, i) == wanted.as_c_str());
                assert_eq!(index.find(0, &node, wanted.as_ptr()), linear, "step {step}");
            }
        }
    }
}
