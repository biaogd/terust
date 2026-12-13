use crate::Vault;
use anyhow::{Result, bail, ensure};
use rusqlite::params;
use std::net::SocketAddr;
use terust_model::{
    Endpoint, ForwardProfile, ForwardTarget, HostId, LocalForwardProfile, SavedForward,
    SavedLocalForward,
};

impl Vault {
    pub fn forwards(&self) -> Result<Vec<SavedForward>> {
        Self::read_forwards(&*self.db()?, None)
    }

    pub(super) fn read_forwards(
        db: &rusqlite::Connection,
        id: Option<i64>,
    ) -> Result<Vec<SavedForward>> {
        let mut query = db.prepare(
            "SELECT id,label,host_id,bind_address,bind_port,kind,destination,destination_port
             FROM local_forwarding WHERE ?1 IS NULL OR id=?1 ORDER BY id DESC",
        )?;
        let mut rows = query.query([id])?;
        let mut rules = Vec::new();
        while let Some(row) = rows.next()? {
            let destination = || -> rusqlite::Result<Endpoint> {
                Ok(Endpoint {
                    address: row.get(6)?,
                    port: row.get(7)?,
                })
            };
            let target = match row.get::<_, String>(5)?.as_str() {
                "local" => ForwardTarget::Local(destination()?),
                "remote" => ForwardTarget::Remote(destination()?),
                "dynamic" => ForwardTarget::Dynamic,
                _ => bail!("Unknown forwarding type"),
            };
            rules.push(SavedForward {
                id: row.get(0)?,
                profile: ForwardProfile {
                    label: row.get(1)?,
                    host: row.get::<_, Option<i64>>(2)?.map(HostId),
                    bind: SocketAddr::new(row.get::<_, String>(3)?.parse()?, row.get(4)?),
                    target,
                },
            });
        }
        Ok(rules)
    }

    pub fn save_forward(&self, id: Option<i64>, rule: &ForwardProfile) -> Result<i64> {
        rule.validate()?;
        let kind = match rule.target {
            ForwardTarget::Local(_) => "local",
            ForwardTarget::Remote(_) => "remote",
            ForwardTarget::Dynamic => "dynamic",
        };
        let dest = rule.target.destination();
        let db = self.db()?;
        let values = params![
            rule.label.trim(),
            rule.host.map(|h| h.0),
            rule.bind.ip().to_string(),
            rule.bind.port(),
            kind,
            dest.map(|d| &d.address),
            dest.map(|d| d.port),
            id,
        ];
        if let Some(id) = id {
            ensure!(
                db.execute(
                    "UPDATE local_forwarding SET label=?1,host_id=?2,bind_address=?3,bind_port=?4,
                 destination=?6,destination_port=?7 WHERE id=?8 AND kind=?5",
                    values,
                )? == 1,
                "This forwarding rule no longer exists or its type changed."
            );
            Ok(id)
        } else {
            db.execute(
                "INSERT INTO local_forwarding(label,host_id,bind_address,bind_port,kind,destination,destination_port,id)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", values,
            )?;
            Ok(db.last_insert_rowid())
        }
    }

    pub fn duplicate_forward(&self, id: i64) -> Result<i64> {
        let db = self.db()?;
        ensure!(db.execute(
            "INSERT INTO local_forwarding(label,host_id,bind_address,bind_port,kind,destination,destination_port)
             SELECT label || ' copy',host_id,bind_address,bind_port,kind,destination,destination_port
             FROM local_forwarding WHERE id=?", [id],
        )? == 1, "This forwarding rule no longer exists.");
        Ok(db.last_insert_rowid())
    }

    pub fn remove_forward(&self, id: i64) -> Result<()> {
        ensure!(
            self.db()?
                .execute("DELETE FROM local_forwarding WHERE id=?", [id])?
                == 1,
            "This forwarding rule no longer exists."
        );
        Ok(())
    }

    pub fn local_forwards(&self) -> Result<Vec<SavedLocalForward>> {
        Ok(self
            .forwards()?
            .into_iter()
            .filter_map(|rule| {
                let ForwardProfile {
                    label,
                    host,
                    bind,
                    target,
                } = rule.profile;
                let ForwardTarget::Local(destination) = target else {
                    return None;
                };
                Some(SavedLocalForward {
                    id: rule.id,
                    profile: LocalForwardProfile {
                        label,
                        host,
                        bind,
                        destination,
                    },
                })
            })
            .collect())
    }

    pub fn save_local_forward(&self, id: Option<i64>, rule: &LocalForwardProfile) -> Result<i64> {
        rule.validate()?;
        self.save_forward(
            id,
            &ForwardProfile {
                label: rule.label.clone(),
                host: rule.host,
                bind: rule.bind,
                target: ForwardTarget::Local(rule.destination.clone()),
            },
        )
    }
}
