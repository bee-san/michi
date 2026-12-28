//! A dictionary of a few words, made by Sudachi's own builder. The real one is
//! 200 MB and isn't in the repository. The demo uses this one too.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use sha2::{Digest, Sha256};
use sudachi::dic::build::DictBuilder;

const HEADER: &str = "index_form,left_id,right_id,cost,headword,pos1,pos2,pos3,pos4,pos5,pos6,reading_form,\
                      normalized_form,dictionary_form,split_a,split_b,split_c,word_structure,synonym_groups";

const COMMON: &str = "名詞,普通名詞,一般,*,*,*";
const VERB: &str = "動詞,一般,*,*,下一段-バ行,終止形-一般";
const HELPER: &str = "動詞,非自立可能,*,*,上一段-マ行,終止形-一般";
const MARK: &str = "補助記号,一般,*,*,*,*";

/// What is written, its kind, and the common spelling if that is another one.
const WORDS: [(&str, &str, &str); 28] = [
    ("夏", "名詞,普通名詞,副詞可能,*,*,*", ""),
    ("海", COMMON, ""),
    ("うみ", COMMON, "海"),
    ("雪", COMMON, ""),
    ("本", COMMON, ""),
    ("事", COMMON, ""),
    ("え", COMMON, ""),
    ("散歩", "名詞,普通名詞,サ変可能,*,*,*", ""),
    ("青い", "形容詞,一般,*,*,形容詞,終止形-一般", ""),
    ("静か", "形状詞,一般,*,*,*,*", ""),
    ("とても", "副詞,*,*,*,*,*", ""),
    ("食べる", VERB, ""),
    ("みる", HELPER, "見る"),
    ("する", "動詞,非自立可能,*,*,サ行変格,終止形-一般", "為る"),
    ("の", "助詞,格助詞,*,*,*,*", ""),
    ("は", "助詞,係助詞,*,*,*,*", ""),
    ("に", "助詞,格助詞,*,*,*,*", ""),
    ("て", "助詞,接続助詞,*,*,*,*", ""),
    ("ね", "助詞,終助詞,*,*,*,*", ""),
    ("ちゃん", "接尾辞,名詞的,一般,*,*,*", ""),
    ("東京", "名詞,固有名詞,地名,一般,*,*", ""),
    ("太郎", "名詞,固有名詞,人名,一般,*,*", ""),
    ("夏目漱石", "名詞,固有名詞,一般,*,*,*", ""),
    ("三", "名詞,数詞,*,*,*,*", ""),
    ("ああ", "感動詞,一般,*,*,*,*", ""),
    ("。", MARK, ""),
    ("「", MARK, ""),
    ("」", MARK, ""),
];

/// Where it is. It has 68 MB, so all tests share one, and it goes with `target`.
/// Other words get another file.
pub fn path() -> PathBuf {
    static MADE: OnceLock<PathBuf> = OnceLock::new();
    MADE.get_or_init(|| {
        let lexicon = lexicon();
        let name: String = Sha256::digest(&lexicon)[..6].iter().map(|byte| format!("{byte:02x}")).collect();
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-dictionary");
        let path = folder.join(format!("{name}.dic"));
        if !path.is_file() {
            std::fs::create_dir_all(&folder).expect("there is room for a folder");
            make(&lexicon, &folder, &path);
        }
        path
    })
    .clone()
}

fn lexicon() -> String {
    let mut lexicon = format!("{HEADER}\n");
    for (word, kind, usual) in WORDS {
        // Longer words are cheaper, so that they win.
        let cost = 9000 - 2000 * word.chars().count() as i64;
        lexicon += &format!("{word},1,1,{cost},,{kind},ア,{usual},,,,,,\n");
    }
    // A form of a verb that isn't the one in dictionaries.
    lexicon += &format!(
        "食べ,1,1,4000,,動詞,一般,*,*,下一段-バ行,連用形-一般,ア,食べる,\"食べる,{VERB},ア\",,,,,\n、,1,1,7000,,{MARK},ア,,,,,,,\n \
         ,1,1,7000,,空白,*,*,*,*,*,ア,,,,,,,\n"
    );
    lexicon
}

/// Two programs can do this at once: each writes its own, and a whole one takes
/// the place of the other.
fn make(lexicon: &str, folder: &Path, path: &Path) {
    let mut file = tempfile::NamedTempFile::new_in(folder).expect("the folder is there");
    let mut builder = DictBuilder::new_system();
    // As large as the real one, because Sudachi's settings for unknown words
    // point into it. Every connection costs nothing.
    builder.read_conn(b"5969 5969\n0 0 0\n".as_slice()).expect("the connections are valid");
    builder.read_lexicon(lexicon.as_bytes()).expect("the words are valid");
    builder.resolve().expect("every reference has its word");
    builder.compile(&mut file).expect("there is room for the dictionary");
    file.persist(path).expect("it can have its name");
}
