//! 家里的出门（家与远征骨架第 6 步，#266）：点收信箱、做任务板上的任务。只有家里有任务板和
//! 信箱，随机图上这里什么都不做，参考玩家在随机图上的走法不变。
use super::{idle, Bot};
use idle_engine::client::api::Engine;
use idle_engine::mech::intent::Command;

impl Bot {
    /// 信箱里有东西就全点收；任务出门了就打；板上有任务、有闲人就挑板上第一个带人出发（不带东西），
    /// 出发后接着打完。先用闲人（点收回来的、刚招来的），不够再从小队里借。
    pub(super) fn errands(&mut self, e: &mut Engine) {
        let v = e.view();
        for p in &v.mailbox {
            let _ = self.act(e, &Command::ClaimParcel { parcel: p.id });
        }
        let v = e.view();
        if v.missions.on.is_none() {
            let Some(m) = v.missions.board.first() else {
                return;
            };
            let mut people: Vec<u32> = v
                .operatives
                .iter()
                .filter(|o| idle(&v, o) && !o.health.down)
                .map(|o| o.id)
                .take(m.party_max)
                .collect();
            // 闲人不够：从人最多的小队里借（小队至少留一个人），回来点收后再补回小队。
            if people.len() < m.party_max {
                if let Some(s) = v.squads.iter().max_by_key(|s| s.members.len()) {
                    let up: Vec<u32> = s
                        .members
                        .iter()
                        .copied()
                        .filter(|id| v.operatives.iter().any(|o| o.id == *id && !o.health.down))
                        .collect();
                    let n = (m.party_max - people.len()).min(s.members.len().saturating_sub(1));
                    let lend: Vec<u32> = up.into_iter().rev().take(n).collect();
                    let keep: Vec<u32> = s
                        .members
                        .iter()
                        .copied()
                        .filter(|id| !lend.contains(id))
                        .collect();
                    if !lend.is_empty()
                        && self
                            .act(
                                e,
                                &Command::SetSquad {
                                    squad: s.id,
                                    members: keep,
                                },
                            )
                            .is_ok()
                    {
                        people.extend(lend);
                    }
                }
            }
            if people.is_empty() {
                return;
            }
            let start = Command::StartMission {
                mission: m.id.clone(),
                people,
                items: Vec::new(),
                // 机器人还不带血瓶（MissionFight 自动打完也不喝）。
                potions: 0,
                kit: Vec::new(),
            };
            if self.act(e, &start).is_err() {
                return;
            }
        }
        let _ = self.act(e, &Command::MissionFight);
    }
}
