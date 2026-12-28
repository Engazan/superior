use super::*;
use rusqlite::{params, OptionalExtension};
impl Db {
    fn task(&self, pane: &str) -> Result<String> {
        Ok(self
            .0
            .query_row("SELECT task FROM tasks WHERE pane=?", [pane], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| pane.into()))
    }
    pub fn context(&self, pane: &str) -> Result<Value> {
        let task = self.task(pane)?;
        let data: Option<String> =
            self.0.query_row("SELECT data FROM context WHERE task=?", [&task], |r| r.get(0)).optional()?;
        Ok(match data {
            Some(s) => serde_json::from_str(&s)?,
            None => json!({"task":task}),
        })
    }
    pub fn update(&self, pane: &str, patch: &Value) -> Result<Value> {
        let mut data = self.context(pane)?;
        for (k, v) in patch.as_object().ok_or_else(|| anyhow::anyhow!("Expected a JSON object"))? {
            ensure!(
                matches!(k.as_str(), "goal" | "done" | "decisions" | "failed" | "tests" | "open" | "next"),
                "Unsupported field"
            );
            let s = v.as_str().ok_or_else(|| anyhow::anyhow!("Expected text"))?;
            data[k] = json!(clip(&clean(s), 2000));
        }
        self.store(&data)?;
        Ok(data)
    }
    fn store(&self, data: &Value) -> Result<()> {
        self.0
            .execute("INSERT OR REPLACE INTO context VALUES(?,?)", params![data["task"].as_str(), data.to_string()])?;
        Ok(())
    }
    pub fn start_task(&self, pane: &str, text: &str) -> Result<()> {
        let mut data = self.context(pane)?;
        if data["original"].is_null() && !text.is_empty() {
            data["original"] = json!(clip(&clean(text), 4096));
            self.store(&data)?;
        }
        Ok(())
    }
    pub fn continue_task(&self, old: &str, new: &str, original: &str) -> Result<String> {
        let mut data = self.context(old)?;
        if data["original"].is_null() {
            data["original"] = json!(clip(&clean(original), 4096));
        }
        self.store(&data)?;
        self.0.execute("INSERT OR REPLACE INTO tasks VALUES(?,?)", params![new, data["task"].as_str()])?;
        Ok(serde_json::to_string_pretty(&data)?)
    }
}
