#!/usr/bin/env bash
# CI 失敗時開 issue（已有開著的 ci-failure issue 就留言，不重複開）；CI 恢復通過時關掉。
# 用法：ci_failure_issue.sh fail|pass   （在 GitHub Actions 裡執行，需要 GH_TOKEN、GITHUB_REPOSITORY、GITHUB_RUN_ID）
set -euo pipefail
mode="$1"
repo="$GITHUB_REPOSITORY"
run_url="$GITHUB_SERVER_URL/$repo/actions/runs/$GITHUB_RUN_ID"
sha="${GITHUB_SHA:0:7}"
open_issue=$(gh api "repos/$repo/issues?labels=ci-failure&state=open&per_page=1" --jq '.[0].number // empty')

if [ "$mode" = "pass" ]; then
  if [ -n "$open_issue" ]; then
    gh api "repos/$repo/issues/$open_issue/comments" -f body="CI 在 commit $sha 恢復通過，自動關閉。[執行紀錄]($run_url)" >/dev/null
    gh api -X PATCH "repos/$repo/issues/$open_issue" -f state=closed >/dev/null
    echo "已關閉 #$open_issue"
  fi
  exit 0
fi

# 失敗：整理失敗的工作與步驟，附上 log 最後幾行
body=$(mktemp)
{
  echo "CI 在 commit \`$sha\`（${GITHUB_REF_NAME:-main}）失敗。[執行紀錄與附件（除錯快照、效能統計）]($run_url)"
  echo
  gh api "repos/$repo/actions/runs/$GITHUB_RUN_ID/jobs?per_page=100" \
    --jq '.jobs[] | select(.conclusion == "failure") | "\(.id)\t\(.name)\t\([.steps[] | select(.conclusion == "failure") | .name] | join("、"))"' |
  while IFS=$'\t' read -r id name steps; do
    echo "### $name"
    echo "失敗的步驟：$steps"
    echo
    echo '```'
    log=""
    # 工作剛結束時 log 可能還沒準備好，重試幾次
    for _ in 1 2 3 4 5; do
      if log=$(gh api "repos/$repo/actions/jobs/$id/logs" 2>/dev/null) && [ -n "$log" ]; then
        break
      fi
      sleep 10
    done
    if [ -n "$log" ]; then
      printf '%s\n' "$log" | sed 's/^[0-9T:.-]*Z //' | grep -v '^##\[group\]\|^##\[endgroup\]' | tail -n 60
    else
      echo "（讀不到 log，請看執行紀錄）"
    fi
    echo '```'
    echo
  done
  echo "處理方式：讀上面的 log；有除錯快照的話下載附件，用 \`rpg-player replay\` 或 MCP 的 replay_report 重播。修好後把快照放進 tests/regressions。"
  echo
  echo "（由 CI 自動建立；之後的失敗會留言在這裡，CI 恢復通過時自動關閉）"
} > "$body"

gh api "repos/$repo/labels" -f name=ci-failure -f color=d73a4a -f description="CI 自動回報的失敗" >/dev/null 2>&1 || true
if [ -n "$open_issue" ]; then
  gh api "repos/$repo/issues/$open_issue/comments" -F body=@"$body" >/dev/null
  echo "已留言在 #$open_issue"
else
  gh api "repos/$repo/issues" -f title="CI 失敗：commit $sha" -F body=@"$body" -f "labels[]=ci-failure" --jq '"已開 #\(.number)"'
fi
