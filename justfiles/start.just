[doc('Start ironstar to look at it, with data of its own outside this folder')]
look:
    {{ nix_cmd }} run .#look

[doc('Start ironstar to change it: what you save is built, and the open pages load again')]
develop:
    just platform up
