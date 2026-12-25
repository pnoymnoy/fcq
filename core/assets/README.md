# fchat3-default.css

F-Chat 3.0's default chat theme, which 3.0 pastes into every HTML log export
(`chat/Logs.vue`); FCQ's 3.0-style exports do the same.

Compiled from F-Chat 3.0's `scss/themes/chat/default.scss`
(https://github.com/f-list/chat3client, MIT License, Copyright (c) 2018 F-List) with
Bootstrap 4.6.2 (MIT License, Copyright (c) 2011-2022 The Bootstrap Authors and Twitter, Inc.):

    sassc -t compressed scss/themes/chat/default.scss fchat3-default.css

(after pointing its `~bootstrap/` imports at Bootstrap's `scss/` folder). 3.0's own build ran
the same sources through sass-loader and cssnano, so the bytes differ slightly; the rules are
the same.
