## 1. Community files (one pull request, DEV-59)

- [x] 1.1 `bug_report.yml` and `feature_request.yml` issue forms (decision 1)
- [x] 1.2 `config.yml`: no blank issues, a link to private vulnerability reporting (decision 2)
- [x] 1.3 `CODE_OF_CONDUCT.md`: Contributor Covenant 2.1 with the conduct contact; linked from `CONTRIBUTING.md` and the README (decision 3)
- [x] 1.4 Check the forms render: open "New issue" on the pushed branch's files with GitHub's form preview, or validate the YAML against the issue-forms schema (done: both forms and the config validate against SchemaStore's github-issue-forms and github-issue-config schemas)
- [x] 1.7 CodeRabbit: the code of conduct in British spelling, with the change noted under "Attribution"; the design says so (decision 3)
- [x] 1.8 CodeRabbit: decision 2 records the alternatives to forms only
- [x] 1.9 CodeRabbit: a non-personal contact address, declined: the owner chose the alias of the already-public commit address (decision 3)
- [x] 1.5 Open the pull request; every CI job passes (done: all checks pass on 4fc4e39)
- [x] 1.6 Verify: CodeRabbit's review handled (done: four findings: three fixed, the contact address kept, which CodeRabbit accepted; no new findings, merge risk minimal; approved by the owner)
