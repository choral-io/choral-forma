---
title: "Staging baseline"
summary: "The 120-second window with replay protection passes all four cases."
type: verification
status: recorded
synthetic: "true"
engagementKey: ENG-SYN-001
result: passed
exitStatus: "0"
commands:
    - node engineering/fixture/scripts/run-regression.mjs --config engineering/fixture/config/staging.json --input engineering/fixture/fixtures/staging-events.json
expected:
    - fixture=ack-window profile=staging cases=4 passed=4 failed=0
failureConditions:
    - A different exit status or case count requires investigation.
relatedTo:
    - verifications/acknowledgement-window-validation
sources:
    - engineering/regression-test
---

# Staging baseline

The 120-second window with replay protection passes all four cases. See the [[engineering/regression-test|regression contract]] for the exact command and [[verifications/acknowledgement-window-validation|combined review]] for the limits of this synthetic run.
