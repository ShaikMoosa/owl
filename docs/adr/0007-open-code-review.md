# ADR 0007 — Open Code Review is advisory AI review

- **Status:** Accepted
- **Decision:** Alibaba Open Code Review (`ocr`) will provide PR review
  comments after version pinning and privacy review. Delegation mode is the
  default local path; native/CI mode uses explicit provider secrets.
  Deterministic clippy, typecheck, lint and tests remain required gates.
- **Consequences:** Findings are triaged for correctness before becoming a
  blocking policy. Code/diff data sent to a model provider is documented and
  secrets never enter committed config/logs. Tracked in Hoopoe E17/SMO-475.
