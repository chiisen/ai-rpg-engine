// 【引擎導覽】擴充腳本（issue #64）：用 Rhai 寫自訂指令與條件。
// 指令：fn 名稱(game, args) 回傳指令陣列；條件：fn 名稱(game, args) 回傳 true／false。
// game 是唯讀的遊戲狀態（level、gold、steps、flags、items、quests……），腳本在沙盒裡跑，不能讀寫檔案。

fn info() {
    #{
        description: "引擎導覽的示範外掛：冒險紀錄與村長的一次性賞金",
        commands: [
            #{ name: "tip", description: "用提示顯示目前的冒險紀錄（等級、步數、打贏幾場）" },
            #{ name: "bonus", description: "依主角等級發賞金（每級 per_level 金幣），並記下已經領過",
               args: #{ per_level: "每一級給幾枚金幣，預設 10" } }
        ],
        conditions: [
            #{ name: "can_bonus", description: "還沒領過村長的賞金" }
        ]
    }
}

fn tip(game, args) {
    let text = `冒險紀錄：Lv ${game.level}，走了 ${game.steps} 步，打贏 ${game.battles_won} 場`;
    [#{ cmd: "toast", text: text }]
}

fn can_bonus(game, args) {
    !(game.flags.plugin_bonus ?? false)
}

fn bonus(game, args) {
    let per = args.per_level ?? 10;
    let gold = game.level * per;
    [
        #{ cmd: "give_gold", amount: gold },
        #{ cmd: "set_flag", flag: "plugin_bonus" },
        #{ cmd: "toast", text: `村長給了你 ${gold} 枚金幣` }
    ]
}
