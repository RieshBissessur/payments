# General

AI usage across this project. Full prompt/response logs per phase:

| Phase               | Log                                             |
| ------------------- | ----------------------------------------------- |
| Test generation     | [test_generation.md](test_generation.md)         |
| Spec generation     | [spec_generation.md](spec_generation.md)         |
| Spec implementation | [spec_implementation.md](spec_implementation.md) |
| Cleanup             | [cleanup.md](cleanup.md)                         |

## Setup

- Harness OpenCode with GLM 5.3, Claude and DeepSeek models
- Skills used are in my registered marketplace - https://github.com/RieshBissessur/skills
  - These include skills for branching, committing, creating MRs, checking pipelines and guidelines on writing rust with convetions
  - Skills are registered globally on machine. Claude marketplace registation added to repo since open code does not have a similar method
  - Skills are hand rolled and either auto invoked or explitly called depending on model and ask.
  - Commit and Pushing including crafting commit messages done for all commits often after changes are reviewed and have changes made by me.
  - Repo initalization, documentation and AGENT.md, actions , precommit-hooks and test data generations done by agents


## General Prompting

### Test Generation

Define input and output test cases based on assumptions, decisions and design choices

Full log: [test_generation.md](test_generation.md)

### Spec Generation

Create a functional high level spec of the system based on the design, desicisons and test cases for a working solution

Full log: [spec_generation.md](spec_generation.md)


### Spec Implementation

Implement the spec as document, ask for clarifications and use git skills to commit and push

Full log: [spec_implementation.md](spec_implementation.md)

### Cleanup

Update documentations and other repo cleanup

Full log: [cleanup.md](cleanup.md)

### Edge Cases

Update documentations and other repo cleanup

Full log: [edge_cases.md](edge_cases.md)


## General Corrections

Results typically need to be corrected, simplified or refactored minorly. Results especialy from the cheaper models needed to have repeated code moved out, tests moved in the consistent places and changes to not over complicate the code for the solution. Some items were repeated from the rust code writing skills in the AGENTS.md but this may be able to steer the agents in the correct direction more constently.
