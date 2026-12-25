//! Find: [`FindBar`], Acrobat's Cmd+F bar over a document (query, "3 of 12", previous and next, an options menu with Whole
//! words only and Case-sensitive, a row to replace, close). The searching and the replacing are the app's.

#[cfg(feature = "suite")]
pub(crate) mod stories;

pub(crate) mod bar;
pub(crate) mod dialog;

pub use bar::{FindBar, FindBarState};
pub use dialog::FindRequest;

halopdf_ui::words! {
    /// The words of the find bar and the Find and Replace dialog.
    #[non_exhaustive]
    pub struct FindLabels {
        find_text: "find.findText" = "Find text";
        searching: template "find.searching" = "Searching… {s}/{p}";
        no_matches: "find.noMatches" = "No matches";
        count: template "find.count" = "{c} of {n}{more}";
        options: "find.options" = "Find options";
        whole_words_only: "find.wholeWordsOnly" = "Whole words only";
        case_sensitive: "find.caseSensitive" = "Case-sensitive";
        close: "find.close" = "Close (Esc)";
        show_replace: "find.showReplace" = "Show replace";
        title: "find.title" = "Find and Replace";
        find_tab: "find.findTab" = "Find";
        replace_tab: "find.replaceTab" = "Replace";
        go_to_tab: "find.goToTab" = "Go To";
        find_what: "find.findWhat" = "Find what:";
        replace_with: "find.replaceWith" = "Replace with:";
        match_case: "find.matchCase" = "Match case";
        whole_words: "find.wholeWords" = "Whole words";
        use_wildcards: "find.useWildcards" = "Use wildcards";
        search_options: "find.searchOptions" = "Search Options";
        match_prefix: "find.matchPrefix" = "Match prefix";
        match_suffix: "find.matchSuffix" = "Match suffix";
        ignore_punctuation: "find.ignorePunctuation" = "Ignore punctuation characters";
        ignore_space: "find.ignoreSpace" = "Ignore white-space characters";
        regular_expressions: "find.regex" = "Regular expressions";
        special: "find.special" = "Special";
        find_next: "find.findNext" = "Find Next";
        find_previous: "find.findPrevious" = "Find Previous";
        replace: "find.replace" = "Replace";
        replace_more: "find.replaceMore" = "Replace…";
        replace_all: "find.replaceAll" = "Replace All";
        replaced: template "find.replaced" = "All done. We made {n} replacements.";
        not_found: template "find.notFound" = "{app} can't find “{text}”.";
        go_to_what: "find.goToWhat" = "Go to what:";
        go_to: "find.goTo" = "Go To";
        clear: "find.clear" = "Clear";
        close_button: "find.closeButton" = "Close";
        highlight_all: "find.highlightAll" = "Highlight All";
        clear_highlight: "find.clearHighlight" = "Clear Highlighting";
        paragraph_mark: "find.paragraphMark" = "Paragraph Mark";
        tab_character: "find.tabCharacter" = "Tab Character";
        any_character: "find.anyCharacter" = "Any Character";
        any_digit: "find.anyDigit" = "Any Digit";
        any_letter: "find.anyLetter" = "Any Letter";
        caret_character: "find.caretCharacter" = "Caret Character";
        em_dash: "find.emDash" = "Em Dash";
        en_dash: "find.enDash" = "En Dash";
        nonbreaking_hyphen: "find.nonbreakingHyphen" = "Nonbreaking Hyphen";
        nonbreaking_space: "find.nonbreakingSpace" = "Nonbreaking Space";
        optional_hyphen: "find.optionalHyphen" = "Optional Hyphen";
        white_space: "find.whiteSpace" = "White Space";
        section_break: "find.sectionBreak" = "Section Break";
        line_break: "find.lineBreak" = "Manual Line Break";
        found_text: "find.foundText" = "Find What Text";
        clipboard_contents: "find.clipboardContents" = "Clipboard Contents";
        column_break: "find.columnBreak" = "Column Break";
        endnote_mark: "find.endnoteMark" = "Endnote Mark";
        footnote_mark: "find.footnoteMark" = "Footnote Mark";
        field_code: "find.fieldCode" = "Field";
        graphic: "find.graphic" = "Graphic";
        page_break: "find.pageBreak" = "Manual Page Break";
        word_start: "find.wordStart" = "Beginning of Word";
        word_end: "find.wordEnd" = "End of Word";
        any_single_character: "find.anySingleCharacter" = "Any Single Character";
        any_run: "find.anyRun" = "Any Number of Characters";
        find_expression: "find.findExpression" = "Find What Expression";
        next: "find.next" = "Next";
        previous: "find.previous" = "Previous";
        special_item: template "find.specialItem" = "{name}  {code}";
        error_too_long: template "find.errorTooLong" = "The Find what text is longer than {max} characters";
        wildcard_unclosed_brace: "find.wildcardUnclosedBrace" = "An opening brace needs a closing brace";
        wildcard_unclosed_bracket: "find.wildcardUnclosedBracket" = "An opening bracket needs a closing bracket";
        wildcard_back_reference: "find.wildcardBackReference" = "Back-references (\\1) work in Replace with, not in Find what";
        wildcard_bad_count: template "find.wildcardBadCount" = "{count} is not a valid count";
        wildcard_count_too_large: template "find.wildcardCountTooLarge" = "Counts go up to {max}";
        wildcard_empty_class: "find.wildcardEmptyClass" = "[ ] needs at least one character";
        wildcard_reversed_range: template "find.wildcardReversedRange" = "[{from}-{to}] is not in ascending order";
        wildcard_refused: "find.wildcardRefused" = "This wildcard pattern can't be searched for";
        regex_unclosed_group: "find.regexUnclosedGroup" = "A ( needs a closing )";
        regex_unopened_group: "find.regexUnopenedGroup" = "A ) has no ( before it";
        regex_unclosed_class: "find.regexUnclosedClass" = "A [ needs a closing ]";
        regex_nothing_to_repeat: "find.regexNothingToRepeat" = "Nothing before the repeat (*, +, ? or a count)";
        regex_bad_repetition: "find.regexBadRepetition" = "A repeat count is a number, a number and a comma, or two numbers with the first not above the second";
        regex_reversed_range: "find.regexReversedRange" = "A range of a [ ] class must go up, as in [a-z]";
        regex_bad_escape: "find.regexBadEscape" = "A \\ must be followed by a character it can escape";
        regex_bad_group_name: "find.regexBadGroupName" = "A group name must be a word, used once";
        regex_unsupported: "find.regexUnsupported" = "Back-references and look-around are not supported";
        regex_bad_flag: "find.regexBadFlag" = "This flag is not supported";
        regex_too_big: "find.regexTooBig" = "The expression is too big";
        regex_invalid: "find.regexInvalid" = "This is not a valid regular expression";
    }
}
