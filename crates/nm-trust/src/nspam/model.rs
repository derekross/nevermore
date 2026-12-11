//! LightGBM text model: just the trees, walked to a raw margin.

pub struct Tree {
    split_feature: Vec<i32>,
    threshold: Vec<f32>,
    left: Vec<i32>,
    right: Vec<i32>,
    leaf: Vec<f32>,
}

pub struct Model {
    trees: Vec<Tree>,
}

fn ints(s: &str) -> Option<Vec<i32>> {
    s.split(' ').filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect()
}
fn floats(s: &str) -> Option<Vec<f32>> {
    s.split(' ').filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect()
}

impl Model {
    pub fn parse(text: &str) -> Option<Model> {
        let mut trees = Vec::with_capacity(512);
        let mut section: Option<std::collections::HashMap<&str, &str>> = None;
        let build = |f: &std::collections::HashMap<&str, &str>| -> Option<Tree> {
            let t = Tree {
                split_feature: ints(f.get("split_feature")?)?,
                threshold: floats(f.get("threshold")?)?,
                left: ints(f.get("left_child")?)?,
                right: ints(f.get("right_child")?)?,
                leaf: floats(f.get("leaf_value")?)?,
            };
            let n = t.split_feature.len();
            (t.threshold.len() == n && t.left.len() == n && t.right.len() == n).then_some(t)
        };
        for raw in text.lines() {
            let line = raw.trim();
            if line.starts_with("Tree=") {
                if let Some(s) = section.take() {
                    trees.push(build(&s)?);
                }
                section = Some(Default::default());
            } else if line == "end of trees" {
                if let Some(s) = section.take() {
                    trees.push(build(&s)?);
                }
                break;
            } else if let Some(s) = section.as_mut()
                && let Some((k, v)) = line.split_once('=')
                && matches!(k, "split_feature" | "threshold" | "left_child" | "right_child" | "leaf_value")
            {
                s.insert(k, v);
            }
        }
        (!trees.is_empty()).then_some(Model { trees })
    }

    pub fn raw_margin(&self, features: &[f32]) -> f64 {
        let mut sum = 0.0f64;
        for t in &self.trees {
            if t.split_feature.is_empty() {
                // A single-leaf tree.
                sum += t.leaf.first().copied().unwrap_or(0.0) as f64;
                continue;
            }
            let mut node: i32 = 0;
            let mut steps = 0;
            while node >= 0 {
                let i = node as usize;
                let idx = t.split_feature[i] as usize;
                let x = features.get(idx).copied().unwrap_or(0.0);
                node = if x <= t.threshold[i] { t.left[i] } else { t.right[i] };
                steps += 1;
                if steps > 10_000 {
                    break;
                }
            }
            sum += t.leaf.get((-node - 1) as usize).copied().unwrap_or(0.0) as f64;
        }
        sum
    }
}
