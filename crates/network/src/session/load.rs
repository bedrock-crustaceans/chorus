#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkLoad {
    #[default]
    Unrestricted,
    Low,
    Medium,
    High,
}
