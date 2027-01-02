"""EngAST prototype: English text in, syntax tree out. Deterministic, no model."""
from .document import DROP, Document, parse
from .lexer import Token
from .tree import Node

__all__ = ["parse", "Document", "Node", "Token", "DROP"]
