use crate::patterns::{Pattern, find};

fn found(p: Pattern, s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    find(p, &c).into_iter().map(|r| c[r].iter().collect()).collect()
}

fn whole(p: Pattern, texts: &[&str]) {
    for text in texts {
        for around in [("", ""), ("电话", "，谢谢"), ("（", "）"), ("请于", "前回复")] {
            assert_eq!(found(p, &format!("{}{text}{}", around.0, around.1)), [*text], "between {around:?}");
        }
    }
}

fn none(p: Pattern, texts: &[&str]) {
    for text in texts {
        assert!(found(p, text).is_empty(), "{text}: {:?}", found(p, text));
    }
}

#[test]
fn chinese_mobile_numbers() {
    whole(
        Pattern::Phone,
        &[
            "13812345678",
            "138 1234 5678",
            "138-1234-5678",
            "19912345678",
            "+8613812345678",
            "+86 138 1234 5678",
            "+86-138-1234-5678",
            "0086 13812345678",
            "8613812345678",
            "(+86)13812345678",
            "１３８１２３４５６７８",
            "１３８－１２３４－５６７８",
        ],
    );
    assert_eq!(found(Pattern::Phone, "手机：13812345678；备用１３９ １２３４ ５６７８。"), ["13812345678", "１３９ １２３４ ５６７８"]);
    // Beside other numbers, as in a row of a table.
    assert_eq!(found(Pattern::Phone, "1 张三 13812345678 110101199001011237 13912345678 2026"), ["13812345678", "13912345678"]);
}

#[test]
fn chinese_landline_and_400_numbers() {
    whole(
        Pattern::Phone,
        &[
            "010-12345678",
            "0571-88888888",
            "0571 8888 8888",
            "0571-8888888",
            "(010)62345678",
            "（0571）88888888",
            "057188888888",
            "02162345678",
            "+86 10 6234 5678",
            "+86-571-88888888",
            "0571-88888888-801",
            "0571-88888888转801",
            "400-123-4567",
            "400-1234-567",
            "4008123456",
            "400 812 3456",
        ],
    );
    // Without a separator, and with a start no local number has, only after a word that says what it is.
    assert_eq!(
        found(Pattern::Phone, "联系电话：01012345678，传真 02112345678，办公电话号码为02512345678"),
        ["01012345678", "02112345678", "02512345678"]
    );
    assert_eq!(found(Pattern::Phone, "13812345678 0571-88888888 4008123456"), ["13812345678", "0571-88888888", "4008123456"]);
}

/// A longer number, a decimal, an amount, a code or a date isn't a phone number for what a part of it looks like.
#[test]
fn other_numbers_are_not_chinese_phone_numbers() {
    none(
        Pattern::Phone,
        &[
            "订单号 202612240013812345678",
            "订单号13812345678901234",
            "条码 6901234567892",
            "2024-13812345678",
            "0.13812345678",
            "13812345678.25",
            "圆周率3.1415926535897932",
            "￥1,381,234.00",
            "A13812345678",
            "13812345678B",
            "12812345678",
            "1381234567",
            "110101199001011237",
            "GB29NWBK60161331926819",
            "DE89 3704 0044 0532 0130 00",
            "6222 0571 8888 8888",
            "0571 8888 8888 1234",
            "2026年12月24日",
            "2026-12-24",
            "编号 0112345678901",
            "100012345678",
        ],
    );
}

/// Lines come joined by one space. A number broken by the end of a line is found whole, wherever it is broken; one broken
/// inside a group of its digits only when no other number stands beside it.
#[test]
fn a_number_broken_at_the_end_of_a_line() {
    whole(
        Pattern::Phone,
        &["138-1234- 5678", "138 1234 5678", "1381 2345678", "13812345 678", "0571- 88888888", "0571-8888 8888", "0571-888 88888", "05 71-88888888"],
    );
    whole(Pattern::IdentityCard, &["11010119900101 1237", "110101 199001011237"]);
    whole(Pattern::Date, &["2026年 12月24日", "2026年12月 24日", "2026年12 月24日", "2026-12- 24", "二〇二六年十二月 二十四日"]);
    // Digits that only add up to a phone number, with more beside them.
    none(Pattern::Phone, &["1500 2026123 88", "12 1500 2026123", "0571-888 88888 2026"]);
}

#[test]
fn chinese_dates() {
    whole(
        Pattern::Date,
        &[
            "2026年12月24日",
            "2026年12月",
            "2026 年 12 月 24 日",
            "26年1月5日",
            "2026年12月24号",
            "二〇二六年十二月二十四日",
            "二零二六年十二月",
            "二○二六年一月三十一日",
            "贰零贰陆年壹拾贰月贰拾肆日",
            "贰零贰陆年零贰月零叁日",
            "二〇二六年正月廿四日",
            "12月24日",
            "十二月二十四日",
            "2026-12-24",
            "2026.12.24",
            "2026/12/24",
            "２０２６年１２月２４日",
            "２０２６－１２－２４",
        ],
    );
    assert_eq!(found(Pattern::Date, "自2026年1月1日起至2026年12月31日止"), ["2026年1月1日", "2026年12月31日"]);
    none(
        Pattern::Date,
        &[
            "2026年",
            "2026年13月",
            "2026年度第12期",
            "12个月",
            "十二月份以前没有年",
            "12026年",
            "共3个月零5日",
            "2026年第3季度",
            "1.2.3",
            "版本2026.13",
            "1234年",
        ],
    );
}

/// Identity numbers with a right check digit and a date that exists; the numbers are made up.
#[test]
fn chinese_identity_numbers() {
    whole(
        Pattern::IdentityCard,
        &[
            "110101199001011237",
            "11010119900307002X",
            "11010119900307002x",
            "１１０１０１１９９００１０１１２３７",
            "110101 19900101 1237",
            "1 1 0 1 0 1 1 9 9 0 0 1 0 1 1 2 3 7",
        ],
    );
    assert_eq!(found(Pattern::IdentityCard, "身份证号：110101199001011237，手机13812345678"), ["110101199001011237"]);
    assert_eq!(found(Pattern::IdentityCard, "1 110101199001011237 13812345678"), ["110101199001011237"]);
    // The old ones of 15 digits.
    whole(Pattern::IdentityCard, &["110101900101123", "330106680229456"]);
    none(
        Pattern::IdentityCard,
        &[
            // The check digit, the province, the date.
            "110101199001011238",
            "990101199001011230",
            "110101199013011234",
            "110101199002301236",
            // Longer numbers and words around it, a decimal.
            "1101011990010112371",
            "9110101199001011237",
            "A110101199001011237",
            "110101199001011237B",
            "0.110101199001011237",
            // Order numbers and others of 15 and 18 digits.
            "202612240000123456",
            "110101901301123",
            "330106690229456",
            "861234567890123",
            "DE89370400440532013000",
        ],
    );
}
