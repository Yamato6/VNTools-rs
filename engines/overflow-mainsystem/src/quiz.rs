//! The quiz of マジカル★ユニティー: `QUIZ/DATA.INI` in `QUIZ.cmp`.
//!
//! The file is a profile (UTF-16LE, no BOM, LF line ends, see [`crate::ini`])
//! in the layout the engine's own profile writer produces:
//!
//! ```text
//! [HEAD]
//! MAX=499
//! [QUIZ0000]
//! QUESTION0=OVAのOは何の略？
//! QUESTION1=
//! QUESTION2=
//! ANSER0=オリジナル
//! ANSER1=大石恵三
//! ANSER2=おっすオラ梧空
//! ANSER3=おいしい生活
//! [QUIZ0001]
//! ...
//! ```
//!
//! `MAX` counts the questions, named `QUIZ%04d` from 0. Each holds the
//! question as three display lines (`QUESTION0..2`, empty when unused) and
//! four answers (`ANSER0..3`, the game's spelling). Values are read as the
//! engine reads profiles, so the trailing spaces a few lines carry are cut;
//! [`Quiz`] keeps the file's lines and rewrites only the values that change,
//! so an unedited file comes back byte for byte. `ANSER0` reads as the
//! right answer in the questions checked by hand; how the game orders and
//! scores the answers is not confirmed yet.

use thiserror::Error;

use crate::ini::Profile;

/// Lines of a question.
pub const QUESTION_LINES: usize = 3;
/// Answers to a question.
pub const ANSWERS: usize = 4;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum QuizError {
    #[error("no [HEAD] MAX")]
    NoCount,
    #[error("[HEAD] MAX is {0}")]
    BadCount(String),
    #[error("[{section}] has no {key}")]
    Missing { section: String, key: String },
}

/// One question.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Question {
    /// The question as shown, one display line each (`QUESTION0..2`).
    pub lines: [String; QUESTION_LINES],
    /// `ANSER0..3`; the first looks like the right one.
    pub answers: [String; ANSWERS],
}

impl Question {
    /// `(key, value)` for each of its keys, in file order.
    fn keys(&self) -> impl Iterator<Item = (String, &str)> {
        let lines = self.lines.iter().enumerate();
        let answers = self.answers.iter().enumerate();
        lines
            .map(|(i, v)| (format!("QUESTION{i}"), v.as_str()))
            .chain(answers.map(|(i, v)| (format!("ANSER{i}"), v.as_str())))
    }
}

/// Every question of `DATA.INI`, in order, and the file they came from.
#[derive(Debug, Clone)]
pub struct Quiz {
    pub questions: Vec<Question>,
    profile: Profile,
}

impl Default for Quiz {
    /// No questions, in the shipped layout.
    fn default() -> Self {
        let text: Vec<u8> = "[HEAD]\nMAX=0\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        Self {
            questions: Vec::new(),
            profile: Profile::parse(&text),
        }
    }
}

/// The section name of question `n`.
pub fn section_name(n: usize) -> String {
    format!("QUIZ{n:04}")
}

impl Quiz {
    /// Reads `DATA.INI`.
    pub fn parse(data: &[u8]) -> Result<Self, QuizError> {
        Self::from_profile(Profile::parse(data))
    }

    /// Reads the questions of a parsed profile. Every key must be there.
    pub fn from_profile(profile: Profile) -> Result<Self, QuizError> {
        let max = profile.get("HEAD", "MAX").ok_or(QuizError::NoCount)?;
        let count: usize = max
            .parse()
            .map_err(|_| QuizError::BadCount(max.to_owned()))?;
        let mut questions = Vec::with_capacity(count.min(10_000));
        for n in 0..count {
            let section = section_name(n);
            let mut q = Question::default();
            let keys: Vec<String> = q.keys().map(|(k, _)| k).collect();
            let values = q.lines.iter_mut().chain(q.answers.iter_mut());
            for (key, value) in keys.into_iter().zip(values) {
                *value = profile
                    .get(&section, &key)
                    .ok_or_else(|| QuizError::Missing {
                        section: section.clone(),
                        key: key.clone(),
                    })?
                    .to_owned();
            }
            questions.push(q);
        }
        Ok(Self { questions, profile })
    }

    /// The file with the questions as they are now: `MAX` and every value
    /// that changed are set in the profile read (new questions go at its
    /// end), so an unedited file comes back byte for byte.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut profile = self.profile.clone();
        let count = self.questions.len().to_string();
        if profile.get("HEAD", "MAX") != Some(count.as_str()) {
            profile.set("HEAD", "MAX", &count);
        }
        for (n, q) in self.questions.iter().enumerate() {
            let section = section_name(n);
            for (key, value) in q.keys() {
                if profile.get(&section, &key) != Some(value) {
                    profile.set(&section, &key, value);
                }
            }
        }
        profile.to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    const SAMPLE: &str = "[HEAD]\nMAX=2\n\
        [QUIZ0000]\nQUESTION0=一行目\nQUESTION1=二行目 \nQUESTION2=\n\
        ANSER0=正解\nANSER1=b\nANSER2=c\nANSER3=d\n\
        [QUIZ0001]\nQUESTION0=Q\nQUESTION1=\nQUESTION2=\n\
        ANSER0=1\nANSER1=2\nANSER2=3\nANSER3=4\n";

    #[test]
    fn reads_and_writes_back() {
        let data = utf16(SAMPLE);
        let quiz = Quiz::parse(&data).unwrap();
        assert_eq!(quiz.questions.len(), 2);
        // The trailing space is cut, as the engine cuts it.
        assert_eq!(quiz.questions[0].lines, ["一行目", "二行目", ""]);
        assert_eq!(quiz.questions[0].answers[0], "正解");
        assert_eq!(quiz.questions[1].answers, ["1", "2", "3", "4"]);
        assert_eq!(quiz.to_bytes(), data);
    }

    #[test]
    fn edits_write_out() {
        let mut quiz = Quiz::parse(&utf16(SAMPLE)).unwrap();
        quiz.questions[1].lines[0] = "What is it?".into();
        let mut added = Question::default();
        added.answers[2] = "new".into();
        quiz.questions.push(added);
        let out = quiz.to_bytes();
        let text = String::from_utf16(
            &out.chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert!(text.starts_with("[HEAD]\nMAX=3\n"));
        assert!(text.contains("QUESTION1=二行目 \n"), "unchanged line kept");
        assert!(text.ends_with("[QUIZ0002]\nQUESTION0=\nQUESTION1=\nQUESTION2=\nANSER0=\nANSER1=\nANSER2=new\nANSER3=\n"));
        assert_eq!(Quiz::parse(&out).unwrap().questions, quiz.questions);

        let mut empty = Quiz::default();
        assert_eq!(empty.to_bytes(), utf16("[HEAD]\nMAX=0\n"));
        empty.questions = quiz.questions.clone();
        assert_eq!(
            Quiz::parse(&empty.to_bytes()).unwrap().questions,
            quiz.questions
        );
    }

    #[test]
    fn errors() {
        let err = |text: &str| Quiz::parse(&utf16(text)).unwrap_err();
        assert_eq!(err("[HEAD]\n"), QuizError::NoCount);
        assert_eq!(err("[HEAD]\nMAX=x\n"), QuizError::BadCount("x".into()));
        assert_eq!(
            err("[HEAD]\nMAX=1\n[QUIZ0000]\nQUESTION0=a\n"),
            QuizError::Missing {
                section: "QUIZ0000".into(),
                key: "QUESTION1".into()
            }
        );
    }
}
