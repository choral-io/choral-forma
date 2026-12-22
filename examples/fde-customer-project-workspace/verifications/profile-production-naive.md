---
title: "Naive production profile"
summary: "Two cases fail with a 120-second window and no replay protection."
type: verification
status: recorded
synthetic: "true"
engagementKey: ENG-SYN-001
result: failed-by-design
exitStatus: "1"
commands:
    - node engineering/fixture/scripts/run-regression.mjs --config engineering/fixture/config/production-naive.json --input engineering/fixture/fixtures/production-events.json
expected:
    - fixture=ack-window profile=production-naive cases=4 passed=2 failed=2
failureConditions:
    - A different exit status or case count requires investigation.
relatedTo:
    - verifications/acknowledgement-window-validation
sources:
    - engineering/regression-test
---

# Naive production profile

Two cases fail with a 120-second window and no replay protection. See the [[engineering/regression-test|regression contract]] for the exact command and [[verifications/acknowledgement-window-validation|combined review]] for the limits of this synthetic run.
