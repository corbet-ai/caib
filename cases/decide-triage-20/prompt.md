Each numbered line below is the short title of an open backlog record of a small infrastructure and
software team. Give each record one class:

A  a deterministic script or one command the lead runs, nothing to design
B  a small, specified code change whose tests are the gate
C  a host command, deployment, dataset or service change
D  design, a subtle port, or anything touching backups, storage, secrets or unlock
E  waits for an owner decision, a name, a login or money
F  its own text says it is done, superseded or a duplicate

When two classes fit, the earlier of this order wins: F, then E, then D, then C, then A, then B.
You have only the titles. Answer with exactly one line per record in the form `N: X` (the number,
a colon, one capital letter) and nothing else.

1. Build caches and compiler toolchains
2. staging plan drift; help-page build
3. Shared volumes to their own top folder
4. billing-export release (linux-pkg)
5. Consumers take csvparse 0.3.2
6. Rewrite importer and report-render; move templates
7. Switch stockreconcile CronJob to stockd
8. "Shipped" has no shipping log
9. syncer swaps interim retry for shared crate
10. Recipients for the key export
11. Shell mailer to Go mailer on web host
12. Switch database backup units to released dbdump
13. Password store three-node HA
14. M4 host step: asset-upload, upload-agent
15. Staging dns reconcile CronJob switch
16. search: failed index read refuses loudly
17. DiskFull alarm: exporter patch, rules commit, repin
18. Renew both signing certs before 2027-03-05
19. M2 print drivers rewrite
20. Callers move to the one rate limiter
